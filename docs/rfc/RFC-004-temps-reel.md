# RFC-004 — Temps réel : WebSocket, présence et gRPC

- **Statut** : Accepted (rétro-documentation de `main` + propositions de convergence)
- **Date** : 2026-12-15
- **Périmètre** : `community_service` (WebSocket, hub, présence, Pub/Sub, gRPC), `chat_service` (client gRPC), `front` (`RealtimeService`, polling)

## Résumé

Le temps réel de `main` repose sur trois mécanismes : un WebSocket servi par `community_service` (`GET /ws`), un bus Redis Pub/Sub pour la diffusion multi-instances des événements de salon, et un serveur gRPC `realtime.v1.RealtimeService` appelé par `chat_service`. La présence est stockée dans Redis et interrogée en polling HTTP côté frontend. Ce RFC documente le protocole et liste les corrections nécessaires.

Le détail du protocole et des séquences est dans [`../architecture/temps-reel.md`](../architecture/temps-reel.md) ; le contrat d'événements dans [`../specifications/contrats.md`](../specifications/contrats.md).

## Comportement actuel (`main`)

- **Handshake applicatif** : `GET /ws` → `HELLO {heartbeat_interval_ms: 30000}` ; le client envoie `IDENTIFY {token}` (JWT RS256 dans le payload, pas dans l'en-tête) → `READY {user_id}` ; puis `SUBSCRIBE`/`UNSUBSCRIBE {channel_id}`, `HEARTBEAT` (réponse `HEARTBEAT_ACK`), `TYPING_START {channel_id}`, `PRESENCE_UPDATE {status}`.
- **Autorisation d'abonnement** : requête SQL vérifiant salon/communauté actifs et droits (`standard` → membre ; `moderator_only` → owner/modérateur). Échec → trame `ERROR` sans fermeture.
- **Présence** : clé Redis `presence:{user_id}` (JSON `status` SCREAMING_SNAKE_CASE + `updated_at`), TTL 45 s, supprimée pour `OFFLINE` ; heartbeat serveur : timeout de lecture 45 s, `HELLO` annonce 30 s ; `touch_heartbeat` prolonge ou recrée `ONLINE`.
- **Diffusion** : `chat_service` → gRPC `PublishEvent` → `community_service` publie sur Redis `channel:{uuid}` → chaque instance `PSUBSCRIBE channel:*` → `hub.broadcast_to_channel` → trames `DISPATCH {event}`.
- **gRPC** : `PublishEvent` (cibles `ChannelId`, `UserId`, `GuildId`), `GetPresences`, `DisconnectUser` ; auth par `x-internal-token` lu au démarrage.
- **Frontend** : `RealtimeService` gère la reconnexion avec backoff, le heartbeat et les abonnements ; le composant chat interroge en plus `unread-count` et `presences` toutes les 10 s ; l'indicateur de saisie est throttlé (envoi toutes les 2 s, affichage 5 s).

## Écarts et limites constatés

| # | Limite | Proposition |
|---|---|---|
| 1 | Validateur JWT distinct (`ws::session::load_jwt_validator`) avec défauts `auth_service`/`mario_chat` | Supprimer le validateur séparé et réutiliser celui de `Config` (`mario-chat-auth`/`mario-chat-services`) ; tester les valeurs par défaut |
| 2 | `IDENTIFY` répété accepté et change l'identité de la session | Refuser un second `IDENTIFY` (`ERROR` ou fermeture) |
| 3 | Présence mono-clé : fermer une session passe `OFFLINE` même si d'autres sessions/instances sont actives | Compter les sessions (`SADD presence_sessions:{user_id} session_id` + TTL par session ou heartbeat par session) et ne supprimer la clé que lorsque la dernière session se ferme |
| 4 | `PresenceUpdate` jamais émis | Publier sur un canal `presence` ou sur les canaux des communautés de l'utilisateur lors des transitions, et consommer côté frontend |
| 5 | Aucune reconnexion du listener Pub/Sub | Boucle de reconnexion avec backoff exponentiel et resynchronisation ; health/ready dégradé si le listener est tombé |
| 6 | `Target::GuildId` seulement loggé avec `delivered=true` | Implémenter (fan-out par communauté via index des salons) ou renvoyer `delivered=false`/`UNIMPLEMENTED` |
| 7 | `Target::UserId` et `DisconnectUser` limités aux sessions locales | Publier un événement de contrôle Redis (canal `user:{id}` / `control`) consommé par toutes les instances, ou router par un registre de sessions dans Redis |
| 8 | `DisconnectUser` ne ferme pas la socket | Envoyer une trame `Close`/notification et annuler le token de lecture de la session |
| 9 | `trace_parent` et `event_type` ignorés | Propager le contexte W3C (`trace_parent`) dans la publication et router par `event_type` ou contrat typé |
| 10 | Événements best-effort sans retry | Outbox côté `chat_service` + consommateur idempotent, ou au minimum métrique d'échec et retry borné |
| 11 | `UNSUBSCRIBE` et `TYPING_START` sans revérification des droits | Conserver un cache de permissions invalidé sur changement de rôle/exclusion ; à défaut revérifier périodiquement |
| 12 | Aucune limite de taille/fréquence des trames | Limiter la taille des messages WS, throttler `TYPING_START` côté serveur |
| 13 | Buffer `mpsc` 128 avec `try_send` : messages abandonnés si plein | Slow consumer policy explicite : fermer la session trop lente ou buffer borné avec métrique |
| 14 | Polling 10 s pour présences et non-lus | Supprimer le polling présences quand `PresenceUpdate` est diffusé ; pousser le `unread-count` via événement ou calcul côté client |
| 15 | Contrat d'événement divergent avec `objectif` | Voir RFC-005 |

## Plan de convergence proposé

### Étape 1 — Correction des défauts critiques (sans changement de contrat)

1. Unifier le validateur JWT.
2. Rejeter le second `IDENTIFY`.
3. Comptage de sessions de présence + ne supprimer `presence:{user_id}` qu'à la fermeture de la dernière session.
4. `Target::GuildId` : renvoyer `UNIMPLEMENTED` tant que non implémenté, ne plus mentir sur `delivered`.
5. Fermeture active de session sur `DisconnectUser`.
6. Reconnexion du listener Pub/Sub.

### Étape 2 — Diffusion fiable et multi-instances

7. Ajouter un canal Redis de contrôle pour `Target::UserId`/`DisconnectUser`, ou un registre de sessions distribué.
8. Propager `trace_parent` et adopter une outbox pour les événements de message.
9. Ajouter `PresenceUpdate` (canal par utilisateur/communauté) et supprimer le polling présences côté frontend.

### Étape 3 — Sécurité et robustesse

10. Limites de trames, rate limit `TYPING_START`, revalidation des permissions après changement de rôle (événement interne ou TTL court).
11. Tests d'intégration WebSocket : handshake, abonnement refusé/accepté, heartbeat/timeout, multi-sessions, reconnexion.
12. Métriques : sessions actives, taille des buffers, événements publiés/abandonnés, durée des appels gRPC.

## Alternatives envisagées

- **WebSocket dans `chat_service`** : aurait simplifié la publication mais imposé des appels de permissions par abonnement et un couplage inverse.
- **Broker durable (NATS JetStream, Kafka)** : livraison fiable et multi-instances native, mais composant lourd pour l'environnement local ; Redis Pub/Sub est déjà présent.
- **Authentification au handshake (header `Authorization` ou cookie)** : évite la trame `IDENTIFY` et le problème de ré-identification, mais demande des adaptations navigateur (pas d'en-tête personnalisé en WebSocket natif) et un flux de ticket éphémère.
- **SSE + HTTP** : plus simple mais unidirectionnel, insuffisant pour saisie/présence.

## Questions ouvertes

- Faut-il un canal Redis par utilisateur (`user:{uuid}`) ou un canal de contrôle unique avec filtrage local des sessions présentes sur l'instance ?
- Quel niveau de garantie de livraison est attendu (au mieux assumé vs outbox) ?
- Comment gérer les changements de rôle en cours de session : fermer les abonnements interdits ou laisser jusqu'à la reconnexion ?
