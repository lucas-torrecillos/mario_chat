# Architecture — temps réel

Ce document décrit la chaîne temps réel réellement implémentée sur `main` : WebSocket client, hub de sessions, présence Redis, bus Redis Pub/Sub et service gRPC `RealtimeService`. Les limites observées sont regroupées en fin de document.

## 1. Vue d'ensemble

```mermaid
flowchart LR
    subgraph Client["Navigateur"]
        WS["RealtimeService Angular\nWebSocket /ws"]
        Poll["Polling HTTP toutes les 10 s\nnon-lus + présences"]
    end

    subgraph CS["community_service"]
        Handler["ws/session.rs\nhandle_socket"]
        Hub["ConnectionHub\nDashMap en mémoire"]
        Presence["PresenceManager"]
        PubSubBus["PubSubBus (PUBLISH)"]
        Listener["run_pubsub_listener\nPSUBSCRIBE channel:*"]
        GRPC["RealtimeGrpcService :50051"]
    end

    R[(Redis)]

    WS -->|"HELLO / IDENTIFY / SUBSCRIBE\nHEARTBEAT / TYPING_START"| Handler
    Handler --> Hub
    Handler --> Presence
    Handler --> PubSubBus
    PubSubBus -->|"channel:{uuid}"| R
    R -->|"channel:*"| Listener
    Listener --> Hub
    Hub -->|"DISPATCH"| WS
    Poll -->|"GET /api/channels/{id}/unread-count\nGET /api/communities/{id}/presences"| CS
    GRPC -->|"PUBLISH channel:{uuid}"| PubSubBus
    GRPC -->|"sessions locales Target::UserId"| Hub
    GRPC -->|"lecture présence"| Presence
    GRPC -.->|"DisconnectUser"| Hub
```

Points structurants :

- Le WebSocket est servi par `community_service` sur `GET /ws` (sans préfixe `/api`, non modifié par Traefik).
- Les événements de messages sont produits par `chat_service`, envoyés en gRPC à `community_service`, publiés dans Redis, puis redistribués aux sessions WebSocket abonnées au salon.
- `ConnectionHub` est **local à une instance** ; seul le Pub/Sub Redis synchronise les événements de salon entre instances.

## 2. Protocole WebSocket

Implémentation : `back/community_service/src/ws/protocol.rs` et `ws/session.rs`.

Les trames sont du JSON avec enveloppe `{"op": "...", "d": ...}`. Le tag est `op`, le contenu `d`.

### 2.1 Client → serveur

| `op` | `d` | Effet |
|---|---|---|
| `IDENTIFY` | `{"token":"<access JWT>"}` | Valide le JWT RS256, associe la session à `sub`, passe la présence à `ONLINE`, répond `READY`. |
| `SUBSCRIBE` | `{"channel_id":"<uuid>"}` | Vérifie en SQL que le salon et la communauté sont actifs et que l'utilisateur peut lire le salon ; ajoute la session aux abonnés locaux. |
| `UNSUBSCRIBE` | `{"channel_id":"<uuid>"}` | Retire la session des abonnés locaux, sans contrôle supplémentaire. |
| `HEARTBEAT` | absent ou `null` | Renouvelle le TTL de présence (`EXPIRE 45`, ou recrée `ONLINE` si absent) et répond `HEARTBEAT_ACK`. |
| `TYPING_START` | `{"channel_id":"<uuid>"}` | Exige un abonnement préalable de la session ; publie `TypingStart` sur `channel:{channel_id}`. |
| `PRESENCE_UPDATE` | `{"status":"ONLINE\|IDLE\|DND\|OFFLINE"}` | Met à jour la clé Redis de présence. Aucun événement n'est diffusé aux autres clients. |

### 2.2 Serveur → client

| `op` | `d` | Moment |
|---|---|---|
| `HELLO` | `{"heartbeat_interval_ms":30000}` | Immédiatement à l'ouverture, avant toute authentification. |
| `READY` | `{"user_id":"<uuid>"}` | Après un `IDENTIFY` valide. |
| `HEARTBEAT_ACK` | absent | En réponse à `HEARTBEAT`. |
| `DISPATCH` | `{"event": {...}}` | Événement de salon ou ciblé utilisateur ; `extra` optionnel n'est jamais renseigné sur `main`. |
| `ERROR` | `{"message":"..."}` | Erreur de protocole, JWT invalide, accès refusé, etc. La connexion n'est pas fermée. |

Forme d'un `DISPATCH` de message sur `main` :

```json
{
  "op": "DISPATCH",
  "d": {
    "event": {
      "type": "MessageCreate",
      "payload": {
        "id": "uuid",
        "channel_id": "uuid",
        "author_id": "uuid",
        "content": "Bonjour",
        "created_at": "2026-12-15T10:00:00Z"
      }
    }
  }
}
```

Les variantes du contrat `RealtimeEvent` sur `main` sont `PresenceUpdate`, `TypingStart`, `MessageCreate`, `MessageDelete` (PascalCase, sans `rename_all`). `MessageDelete` contient `{"message_id","channel_id"}`. Voir [`../specifications/contrats.md`](../specifications/contrats.md) pour le contrat complet et la comparaison avec `objectif`.

## 3. Cycle de vie d'une session

### 3.1 Connexion et authentification

1. `GET /ws` → upgrade, `HELLO` envoyé via le canal `mpsc` de la session (buffer 128).
2. La boucle de lecture attend des trames texte, `Ping`/`Pong` ou `Close`. Un timeout de 45 s (`HEARTBEAT_TIMEOUT_SECS`) ferme la session si aucune activité n'est reçue.
3. `IDENTIFY {token}` : le JWT est validé par `state.jwt_validator`. En cas de succès, `user_id` est mémorisé, `hub.set_user` est appelé, la présence passe à `ONLINE`, `READY` est envoyé.
4. Un second `IDENTIFY` est accepté et remplace l'utilisateur de la session (changement d'identité possible sur une même socket).

> **Validateur JWT distinct.** `community_service/src/main.rs` crée d'abord un validateur à partir de `Config`, puis **l'écrase** par `ws::session::load_jwt_validator().map(Arc::new)`. Ce dernier lit `JWT_PUBLIC_KEY_PEM` ou, en repli, le fichier pointé par `JWT_PUBLIC_KEY_PATH`, et utilise par défaut `JWT_ISSUER=auth_service` et `JWT_AUDIENCE=mario_chat` — et non les défauts du service (`mario-chat-auth` / `mario-chat-services`). Le même `Option<Arc<JwtValidator>>` sert aussi au middleware HTTP `AuthUser`. Conséquence : sans `JWT_ISSUER`/`JWT_AUDIENCE` explicites (ou si la clé n'est pas lisible), HTTP et WebSocket peuvent rejeter des JWT pourtant valides. Compose fournit ces variables, ce qui masque le problème en local.

### 3.2 Abonnement à un salon

La requête SQL vérifie simultanément :

```sql
SELECT EXISTS(
  SELECT 1
  FROM channels ch
  JOIN communities co ON co.id = ch.community_id
  LEFT JOIN community_members cm
    ON cm.community_id = ch.community_id AND cm.user_id = $2
  WHERE ch.id = $1
    AND ch.deleted_at IS NULL
    AND co.deleted_at IS NULL
    AND (
      (ch.visibility = 'moderator_only' AND cm.role IN ('owner', 'moderator'))
      OR (ch.visibility = 'standard' AND cm.user_id IS NOT NULL)
    )
)
```

- Un abonnement réussi n'envoie pas d'accusé de réception ; seul un échec produit `ERROR`.
- `SUBSCRIBE` est idempotent côté `HashSet` de la session.
- `UNSUBSCRIBE` retire la session localement même si elle n'était pas abonnée.
- `TYPING_START` exige que `channel_id` figure dans les abonnements de la session, mais ne republie pas de vérification SQL.

### 3.3 Heartbeat et fermeture

- `HELLO.heartbeat_interval_ms = 30000` ; le client envoie `HEARTBEAT` à cet intervalle.
- Côté serveur, **toute trame texte** (y compris `SUBSCRIBE` ou une trame invalide), `Ping` et `Pong` réinitialisent le timeout de 45 s.
- Sur `Close`, erreur de lecture ou timeout : `hub.unregister(session_id)` retire la session et ses abonnements ; si la session était identifiée, `presence.set_status(user_id, OFFLINE)` supprime la clé `presence:{user_id}`.
- Le writer task est attendu au maximum 2 s.

### 3.4 Présence

Implémentation : `back/community_service/src/presence/mod.rs`.

- Clé : `presence:{user_id}`.
- Valeur pour `ONLINE`/`IDLE`/`DND` : JSON `{"status":"<SCREAMING_SNAKE_CASE>","updated_at":"<RFC3339>"}` avec `SET EX 45`.
- `OFFLINE` : `DEL` de la clé.
- Lecture : clé absente ou JSON invalide ⇒ `{"status":"OFFLINE","updated_at":<now>}`.
- `touch_heartbeat` : si la clé existe, `EXPIRE 45` ; sinon recrée `ONLINE` (un utilisateur `IDLE`/`DND` dont la clé a expiré repasse donc `ONLINE` au heartbeat suivant).
- La présence n'est **pas** diffusée en WebSocket sur `main` : le front interroge périodiquement `GET /api/communities/{id}/presences`.

## 4. Redis Pub/Sub

Implémentation : `back/community_service/src/pubsub/mod.rs`.

- Topic : `channel:{channel_id}`.
- Payload publié : `{"event":<RealtimeEvent>}`.
- Chaque instance de `community_service` lance `run_pubsub_listener` au démarrage : `PSUBSCRIBE channel:*`, puis conversion du nom de topic en UUID et `hub.broadcast_to_channel(channel_id, DISPATCH{event})`.
- La diffusion locale utilise `try_send` sur le canal `mpsc` de chaque session : si le buffer de 128 messages est plein, le message est abandonné avec un log d'avertissement (pas de backpressure).
- En cas d'échec de connexion ou de `PSUBSCRIBE` au démarrage, le listener logue et **retourne définitivement** ; il n'y a pas de reconnexion. Une coupure ultérieure du flux termine également la tâche sans relance.

## 5. Service gRPC `RealtimeService`

Implémentation : `back/community_service/src/grpc/mod.rs`, `back/proto/realtime.proto`, client `back/chat_service/src/realtime.rs`.

- Adresse d'écoute : `GRPC_ADDR` (défaut `0.0.0.0:50051`), non publiée par Compose sur `main`.
- Authentification : intercepteur lisant `x-internal-token` (ou, sur `objectif`, `Authorization: Bearer`) et comparant à `INTERNAL_SERVICE_TOKEN` chargé **au démarrage** du serveur gRPC. Un jeton vide rejette tous les appels.
- `PublishEvent` :
  - désérialise `payload_json` en `RealtimeEvent` (le champ `event_type` n'est pas utilisé pour le routage ni pour la sérialisation) ;
  - `Target::ChannelId(uuid)` : `PUBLISH channel:{uuid}` puis réponse `delivered: true` ;
  - `Target::UserId(uuid)` : envoie `DISPATCH` aux sessions **locales** de cet utilisateur ;
  - `Target::GuildId` : simple log `debug`, aucune diffusion, réponse `delivered: true` ;
  - `trace_parent` : ignoré.
- `GetPresences` : lit Redis pour chaque UUID fourni ; retourne le statut proto et `updated_at_unix`. UUID invalide ⇒ `INVALID_ARGUMENT`.
- `DisconnectUser` : retire les sessions locales de l'utilisateur du hub et compte `sessions_closed`. Aucune trame `Close` n'est envoyée et la boucle de lecture de la session n'est pas réveillée ; la socket peut donc rester ouverte jusqu'à son timeout heartbeat.

Côté `chat_service` :

- Le client gRPC est construit au démarrage avec `connect_lazy()` vers `REALTIME_SERVICE_URL` (défaut `http://127.0.0.1:50051`), timeouts 2 s / 5 s.
- `publish_event` sérialise l'événement, ajoute `x-internal-token = INTERNAL_SERVICE_TOKEN`, appelle `PublishEvent`, et remonte une erreur si `delivered=false` ou si l'appel échoue.
- La publication est **best-effort** : `create_message` et `delete_message` loguent un warning en cas d'échec et renvoient quand même `201`/`204`. Aucune file de retry ni outbox.

## 6. Limites et défauts connus sur `main`

| # | Constat | Impact | Référence |
|---|---|---|---|
| 1 | Validateur JWT WS distinct du validateur de `Config`, avec défauts `auth_service` / `mario_chat` | Rejets d'authentification si les variables d'env ne sont pas toutes définies ; HTTP et WS dépendent du même validateur rechargé | `community_service/src/main.rs`, `ws/session.rs::load_jwt_validator` |
| 2 | `IDENTIFY` répété accepté et change l'utilisateur de la session | Détournement d'une session déjà authentifiée | `ws/session.rs` |
| 3 | Présence mono-clé sans comptage de sessions | Fermer un onglet passe l'utilisateur `OFFLINE` alors qu'un autre onglet/une autre instance est connecté | `ws/session.rs`, `presence/mod.rs` |
| 4 | `PRESENCE_UPDATE` et `PresenceUpdate` ne sont jamais diffusés | Les autres clients ne voient les changements qu'au prochain polling HTTP (10 s) | `ws/session.rs`, contrat |
| 5 | Aucune reconnexion du listener Redis Pub/Sub | Après une coupure Redis ou un échec initial, plus aucun événement de salon n'atteint l'instance | `pubsub/mod.rs` |
| 6 | `Target::GuildId` non implémenté mais renvoie `delivered=true` | Faux positifs pour un appelant | `grpc/mod.rs` |
| 7 | `Target::UserId` et `DisconnectUser` limités aux sessions locales | Comportement incomplet en multi-instances ; pas de diffusion Redis pour ces cibles | `grpc/mod.rs`, `ws/mod.rs` |
| 8 | `DisconnectUser` ne ferme pas activement la socket | Déconnexion effective retardée jusqu'au timeout (45 s) ou à la fermeture client | `ws/mod.rs::disconnect_user` |
| 9 | `trace_parent` et `event_type` ignorés | Pas de propagation distribuée ni de routage par type | `grpc/mod.rs` |
| 10 | Événements de messages non fiables (best-effort) | Un message créé/supprimé pendant une panne gRPC/Redis n'est pas rediffusé ; le client doit recharger l'historique | `chat_service/src/api.rs`, `realtime.rs` |
| 11 | `UNSUBSCRIBE` et `TYPING_START` sans revérification des droits | Un utilisateur exclu garde l'abonnement jusqu'à la fin de la session ; le contrôle se fait à l'abonnement | `ws/session.rs` |
| 12 | Aucune limite de messages entrants / taille de trame explicite | Un client peut envoyer de gros messages ou spammer `TYPING_START` | `ws/session.rs` |

La convergence de ces points est traitée dans [`../rfc/RFC-004-temps-reel.md`](../rfc/RFC-004-temps-reel.md) et [`../plans/ecarts-documentation-et-dette.md`](../plans/ecarts-documentation-et-dette.md).
