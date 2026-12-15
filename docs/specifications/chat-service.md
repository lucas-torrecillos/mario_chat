# Spécification — `chat_service`

- **Statut global** : Implémenté (`main`) pour la messagerie, l'historique et les états de lecture ; plusieurs limites d'exploitation et de contrat.
- **Sources** : `back/chat_service/src/*`, `back/chat_service/migrations/*`.
- **Documents liés** : [RFC-003](../rfc/RFC-003-messagerie-read-states.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [ADR-005](../decisions/ADR-005-decoupage-community-chat-et-api-interne.md), [modèle de données](../architecture/modele-donnees.md), [temps réel](../architecture/temps-reel.md).

## 1. Rôle et périmètre

`chat_service` gère les messages des salons, l'historique paginé, la suppression logique, l'état de lecture par utilisateur/salon et le compteur de non-lus. Il possède la base `messaging_db`.

Il **ne connaît ni les utilisateurs ni les salons** : à chaque requête, il valide le JWT (via `shared_auth`), puis interroge `community_service` en HTTP interne pour obtenir les permissions sur le salon. Après création ou suppression d'un message, il publie un événement temps réel via le client gRPC de `community_service` (best-effort).

## 2. Configuration

| Variable | Obligatoire | Défaut | Usage |
|---|---|---|---|
| `HOST` | non | `0.0.0.0` | Adresse d'écoute HTTP |
| `PORT` | non | `8083` | Port HTTP |
| `DATABASE_URL` | oui | — | PostgreSQL `messaging_db` |
| `JWT_PUBLIC_KEY_PEM` | oui | — | Vérification des access tokens |
| `JWT_ISSUER` | non | `mario-chat-auth` | Issuer attendu |
| `JWT_AUDIENCE` | non | `mario-chat-services` | Audience attendue |
| `COMMUNITY_SERVICE_URL` | non | `http://127.0.0.1:8082` | Base URL de l'API interne community |
| `REALTIME_SERVICE_URL` | non | `http://127.0.0.1:50051` | Endpoint gRPC Realtime de community |
| `INTERNAL_SERVICE_TOKEN` | oui | — (erreur si vide/espaces) | En-tête `x-internal-token` vers community et gRPC |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | non | désactivé (vide/absent) | Si défini non vide, télémétrie `shared_telemetry` (`chat_service`) ; sinon logs `tracing` |
| `RUST_LOG` | non | `info` | Filtre des logs en mode local |

**Écart de nommage** : `chat_service` lit `OTEL_EXPORTER_OTLP_ENDPOINT`, alors que `community_service` lit `OTLP_ENDPOINT` ; aucune des deux n'est présente dans `compose.yaml` sur `main`.

Clients sortants :

- HTTP `reqwest` : `connect_timeout = 2 s`, `timeout = 5 s`, redirections désactivées.
- gRPC `tonic` : endpoint en **connexion paresseuse** (`connect_lazy`), `connect_timeout = 2 s`, `timeout = 5 s`.

## 3. Modèle de données (`messaging_db`)

### Table `messages`

| Colonne | Type / contrainte | Remarque |
|---|---|---|
| `id` | `UUID PRIMARY KEY` | Généré par le service (`Uuid::new_v4()`) |
| `channel_id` | `UUID NOT NULL` | Aucune FK (le salon vit dans `community_db`) |
| `author_id` | `UUID NOT NULL` | Aucune FK (l'utilisateur vit dans `identity_db`) |
| `content` | `TEXT NOT NULL` | Stocké **tel quel**, non trimé après validation |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | Le service fournit explicitement `Utc::now()` |
| `deleted_at` | `TIMESTAMPTZ NULL` | Suppression logique |

Index : `idx_messages_channel_created ON messages (channel_id, created_at DESC, id DESC)`.

### Table `read_states`

| Colonne | Type / contrainte |
|---|---|
| `user_id` | `UUID NOT NULL` |
| `channel_id` | `UUID NOT NULL` |
| `last_read_message_id` | `UUID NOT NULL REFERENCES messages(id)` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

Clé primaire composite `(user_id, channel_id)`.

## 4. Authentification et format des erreurs

### `AuthenticatedUser`

- En-tête `Authorization: Bearer <token>` obligatoire sur toutes les routes `/channels/*`.
- `401` texte brut (pas de JSON) :
  - absent/illisible : `"Missing or invalid Authorization header"` ;
  - préfixe autre que `Bearer ` : `"Invalid authorization scheme"` ;
  - JWT invalide/expiré : `"Invalid or expired access token"`.
- Claims utilisés : `sub` → `user_id`.

### Format des erreurs

Toutes les erreurs de `chat_service` (handler ou extracteur) sont des réponses **texte brut** `(StatusCode, String)` ou `(StatusCode, &'static str)`. Il n'y a **aucun** `ProblemDetails` ni JSON d'erreur structuré. C'est une incohérence de contrat avec `auth_service` (JSON `{error,message}`) et `community_service` (`ProblemDetails`).

## 5. Vérification des permissions auprès de `community_service`

Fonction `community::check_permissions(state, channel_id, user_id)` appelée avant chaque opération :

- Requête : `GET {COMMUNITY_SERVICE_URL}/internal/channels/{channel_id}/permissions/{user_id}` avec en-tête `x-internal-token: INTERNAL_SERVICE_TOKEN`.
- Interprétation de la réponse :

| Situation | Réponse `chat_service` |
|---|---|
| Erreur réseau / connexion impossible | `503 "Community Service unavailable"` |
| HTTP `404` | `404 "Channel not found"` |
| HTTP autre que `200`/`404` (y compris `401` si token interne erroné) | `502 "Community Service request failed"` |
| JSON invalide ou `channel_id`/`user_id` ne correspondant pas à la requête | `502 "Invalid Community Service response"` |
| `200` avec `can_read == false` (sur les lectures) | `403 "You cannot access this channel"` |
| `200` avec `can_post == false` (sur création) | `403 "You cannot post messages in this channel"` |

- `DELETE /messages/{id}` vérifie seulement `can_read` puis s'appuie sur `can_moderate_messages` dans la requête SQL. `PUT /read-state`, `GET /read-state`, `GET /unread-count`, `GET /messages` vérifient `can_read`.
- Le service ne met pas en cache les permissions ; chaque requête effectue un aller-retour HTTP vers community (dépendance synchrone : si community est indisponible, chat renvoie `503`).

## 6. Endpoints HTTP

Préfixe public via Traefik : `/api/channels/{channel_id}/...` (routage regex dédié dans Traefik, voir [infrastructure](infrastructure.md)). En direct : `/channels/{channel_id}/...`.

### 6.1 `GET /health`

- **Auth** : aucune.
- **Comportement** : exécute `SELECT 1` sur PostgreSQL.
- **Réponses** :
  - `200` texte `"Chat Service is running"` ;
  - `503` texte `"Database unavailable"`.
- **Partiel** : ce probe mélange liveness et readiness ; il n'y a pas de `GET /ready` distinct sur `main` (ajouté dans `objectif`).

### 6.2 `POST /channels/{channel_id}/messages`

- **Auth** : JWT + permission `can_post`.
- **Corps JSON** : `{"content": "Bonjour Mario"}`.
- **Validations** (service `create_message`) :
  - `content.trim().is_empty()` → `400 "Message cannot be empty"` ;
  - `content.chars().count() > 2000` → `400 "Message is too long"` (comptage en caractères Unicode).
- **Stockage** : le contenu est enregistré **non trimé** (les espaces en début/fin sont conservés) ; l'identifiant et `created_at` sont générés côté service.
- **Événement temps réel** : après insertion, construit `RealtimeEvent::MessageCreate(MessageCreated { id, channel_id, author_id, content, created_at })` et appelle `realtime::publish_event` via gRPC (`event_type = "MESSAGE_CREATE"`, cible `ChannelId`, `trace_parent` vide, metadata `x-internal-token`).
  - Best-effort : toute erreur (sérialisation, gRPC, `delivered=false` → `"Event delivery failed"`) est journalisée en `warn!` mais **n'affecte pas** la réponse HTTP.
- **Réponse** : `201 Created` + `Message` :

```json
{
  "id": "<uuid>",
  "channel_id": "<uuid>",
  "author_id": "<uuid>",
  "content": "Bonjour Mario",
  "created_at": "2026-12-15T10:00:00Z",
  "deleted_at": null
}
```

- **Erreurs** : `400` (contenu), `401` (JWT), `403` (`can_post`), `404` (salon), `502`/`503` (community indisponible/réponse invalide), `500 "Failed to create message"` (erreur SQL).

### 6.3 `GET /channels/{channel_id}/messages`

- **Auth** : JWT + `can_read`.
- **Paramètres de requête** :
  - `limit` : optionnel, défaut `50`, doit être dans `1..100` inclus, sinon `400 "Invalid history limit"` (aucun clamp) ;
  - `before` : UUID optionnel d'un message servant de curseur.
- **Comportement SQL** :
  - filtre `channel_id = $1 AND deleted_at IS NULL` ;
  - si `before` est fourni : `(created_at, id) < (created_at, id)` du message `before` **appartenant au même salon** ; si `before` est inconnu ou d'un autre salon, le sous-`SELECT` retourne `NULL` et le comparaison est fausse → résultat vide ;
  - tri `created_at DESC, id DESC` ; `LIMIT $2`.
- **Réponse** : `200` + tableau JSON `Message[]` (les messages supprimés sont exclus). Il n'y a **pas** de `next_cursor` : le client réutilise l'`id` du dernier message comme `before` pour la page suivante.
- **Erreurs** : `400`, `401`, `403`, `404`, `500 "Failed to retrieve messages"`, `502`/`503`.

### 6.4 `DELETE /channels/{channel_id}/messages/{message_id}`

- **Auth** : JWT + `can_read`.
- **Comportement** :
  - `UPDATE messages SET deleted_at = NOW() WHERE id = $1 AND channel_id = $2 AND (author_id = $3 OR $4::BOOLEAN) AND deleted_at IS NULL`, où `$4 = can_moderate_messages`.
  - Si une ligne est affectée (`true`) : publie `RealtimeEvent::MessageDelete(MessageDeleted { message_id, channel_id })` via gRPC (`event_type = "MESSAGE_DELETE"`, best-effort, warning en cas d'échec), puis `204 No Content`.
  - Si aucune ligne (`false`) : message inexistant, déjà supprimé, d'un autre salon, ou auteur différent sans droit de modération → `404 "Message not found"` (volontairement indiscernable).
- **Erreurs** : `401`, `403 "You cannot access this channel"`, `404`, `500 "Failed to delete message"`, `502`/`503`.

### 6.5 `GET /channels/{channel_id}/read-state`

- **Auth** : JWT + `can_read`.
- **Comportement** : lit `read_states` pour `(user_id, channel_id)`.
- **Réponse** : `200` + `ReadState` ou littéral `null` si aucun état n'existe :

```json
{
  "user_id": "<uuid>",
  "channel_id": "<uuid>",
  "last_read_message_id": "<uuid>",
  "updated_at": "2026-12-15T10:01:00Z"
}
```

- **Erreurs** : `401`, `403`, `404`, `500 "Failed to retrieve read state"`, `502`/`503`.

### 6.6 `PUT /channels/{channel_id}/read-state`

- **Auth** : JWT + `can_read`.
- **Corps JSON** : `{"message_id": "<uuid>"}`.
- **Comportement** :
  1. Vérifie que le message existe et n'est pas supprimé (`get_message` filtre `deleted_at IS NULL`). Absent → `404 "Message not found"`.
  2. Vérifie qu'il appartient au salon : sinon `400 "Message does not belong to this channel"` (un message d'un autre salon est donc `400`, pas `404`).
  3. Upsert SQL `INSERT ... ON CONFLICT (user_id, channel_id) DO UPDATE SET last_read_message_id = EXCLUDED..., updated_at = NOW()` avec la condition de **monotonie** : la mise à jour n'a lieu que si `(incoming.created_at, incoming.id) > (current.created_at, current.id)`. Un message plus ancien que l'état courant ne fait pas régresser l'état.
  4. Si l'upsert ne retourne rien (pas d'avancement), relit et renvoie l'état existant.
- **Réponse** : `200` + `ReadState`.
- **Erreurs** : `400`, `401`, `403`, `404`, `500 "Failed to update read state"` / `"Failed to retrieve read state"` selon l'étape, `502`/`503`.
- **Note** : le service refuse un message déjà supprimé (404) ; en revanche, un état de lecture déjà enregistré dont le message est supprimé par la suite reste valide et continue d'être utilisé par le comptage des non-lus.

### 6.7 `GET /channels/{channel_id}/unread-count`

- **Auth** : JWT + `can_read`.
- **Comportement** : compte les messages non supprimés du salon tels que :
  - s'il n'existe aucun `read_state` pour `(user_id, channel_id)` : tous les messages non supprimés du salon sont comptés ;
  - sinon : les messages dont `(created_at, id)` est strictement supérieur à celui du `last_read_message_id` de l'état de lecture.
- **Réponse** : `200` `{"unread_count": 3}`.
- **Erreurs** : `401`, `403`, `404`, `500 "Failed to retrieve unread count"`, `502`/`503`.

## 7. Publication temps réel (gRPC client)

- Événements émis :
  - `MESSAGE_CREATE` avec `RealtimeEvent::MessageCreate(MessageCreated { id, channel_id, author_id, content, created_at })` ;
  - `MESSAGE_DELETE` avec `RealtimeEvent::MessageDelete(MessageDeleted { message_id, channel_id })`.
- `payload_json` = sérialisation JSON de `RealtimeEvent` (voir [contrats](contrats.md) pour les noms de variantes exacts sur `main`).
- `trace_parent` est toujours vide (`String::new()`).
- Cible : `Target::ChannelId(channel_id.to_string())` uniquement.
- Si le serveur renvoie `delivered = false`, le client retourne l'erreur `"Event delivery failed"` (loggée en warning par l'appelant, sans impact sur la réponse HTTP).
- Aucun rattrapage : si la publication échoue, l'événement est perdu (le message reste lisible via l'historique HTTP).

## 8. Observabilité et cycle de vie

- **Logs** : si `OTEL_EXPORTER_OTLP_ENDPOINT` est absent/vide, `tracing_subscriber::fmt` avec filtre `RUST_LOG` ou `info` (format texte par défaut, pas JSON) ; sinon `shared_telemetry::init_telemetry("chat_service", endpoint)`.
- **Probes** : `GET /health` seulement (avec ping DB). Pas de `/ready` sur `main`.
- **Arrêt gracieux** : absent (`axum::serve(listener, app).await`).
- **Migrations** : exécutées au démarrage via `database::migrate`.
- **Serveur gRPC entrant** : aucun (client uniquement).

## 9. Matrice de statut

| Élément | Statut | Précision |
|---|---|---|
| Création / historique / suppression logique de messages | Implémenté (`main`) | Contenu non trimé, max 2000 caractères |
| Permissions via API interne community | Implémenté (`main`) | Appel HTTP synchrone par requête |
| Read-state monotone, non-lus | Implémenté (`main`) | `GET read-state` peut retourner `null` |
| Publication temps réel gRPC | Implémenté (`main`) | Best-effort, pas de retry ni d'outbox |
| Suppression par l'auteur ou un modérateur | Implémenté (`main`) | Soft delete |
| `/health` avec ping DB | Implémenté (`main`) | Pas de `/ready` séparé |
| Télémétrie OTLP | Partiel (`main`) | Variable non présente dans Compose |
| Erreurs JSON uniformes | Non implémenté | Texte brut partout |
| `GET /ready` + arrêt gracieux | Conçu non développé (`objectif`) | Ajoutés dans `objectif` |
| Reconnexion / retry des événements temps réel | Non implémenté | Échec = warning |

## 10. Critères d'acceptation vérifiables

1. `POST /channels/{id}/messages` avec un contenu vide ou composé d'espaces renvoie `400 "Message cannot be empty"` ; avec 2001 caractères, `400 "Message is too long"`.
2. Un message de 2000 caractères est accepté et stocké sans troncature ; les espaces de début/fin sont conservés dans le contenu renvoyé.
3. `GET /channels/{id}/messages?limit=0` ou `limit=101` renvoie `400 "Invalid history limit"` ; sans paramètre, retourne au plus 50 messages non supprimés triés du plus récent au plus ancien.
4. `DELETE` par un auteur sur son message renvoie `204`, rend le message invisible dans l'historique et publie `MESSAGE_DELETE` ; un second `DELETE` renvoie `404 "Message not found"`.
5. `DELETE` par un membre non auteur et non modérateur renvoie `404 "Message not found"`.
6. `PUT /read-state` avec un message d'un autre salon renvoie `400 "Message does not belong to this channel"` ; avec un message antérieur à l'état courant, l'état ne régresse pas.
7. `GET /unread-count` sans état de lecture renvoie le nombre total de messages non supprimés du salon.
8. Si `community_service` est arrêté, toute requête `/channels/*` authentifiée renvoie `503 "Community Service unavailable"`.
