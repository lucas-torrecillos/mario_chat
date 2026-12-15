# ADR-006 — Temps réel : WebSocket sur community, Redis Pub/Sub et gRPC

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Les messages et la saisie doivent être diffusés instantanément aux membres d'un salon. `chat_service` écrit les messages, mais `community_service` connaît les salons et les adhésions et constitue le point d'entrée WebSocket le plus naturel. Il faut aussi pouvoir déployer plusieurs instances de `community_service` sans que les sessions WebSocket soient toutes sur la même machine.

## Décision

- Servir le WebSocket **`GET /ws`** depuis `community_service`, avec un protocole JSON `op`/`d` (`HELLO`, `IDENTIFY`, `READY`, `SUBSCRIBE`, `UNSUBSCRIBE`, `HEARTBEAT`, `HEARTBEAT_ACK`, `TYPING_START`, `PRESENCE_UPDATE`, `DISPATCH`, `ERROR`).
- Maintenir les sessions locales dans un `ConnectionHub` en mémoire (`DashMap<Uuid, ClientSession>` + index `channel_id → sessions`).
- Diffuser les événements de salon via **Redis Pub/Sub** (`channel:{uuid}`) : chaque instance de `community_service` exécute `PSUBSCRIBE channel:*` et redistribue localement.
- Exposer un serveur **gRPC `realtime.v1.RealtimeService`** dans `community_service` sur `:50051` (`GRPC_ADDR`) : `PublishEvent`, `GetPresences`, `DisconnectUser`. `chat_service` est client et publie les événements `MessageCreate`/`MessageDelete` de manière **best-effort**.
- Stocker la présence dans **Redis** (`presence:{user_id}`, JSON statut + `updated_at`, TTL 45 s, suppression pour `OFFLINE`) et exposer `GET /api/communities/{id}/presences` pour le polling HTTP.
- Authentifier les WebSockets par JWT dans la trame `IDENTIFY` (pas dans le handshake) ; authentifier gRPC par `x-internal-token`.

## Alternatives envisagées

- **WebSocket dans `chat_service`** : aurait obligé `chat_service` à interroger `community_service` pour chaque abonnement et à gérer les rôles en temps réel.
- **Stream SSE** : plus simple, mais unidirectionnel ; la saisie, la présence et les commandes client exigent un canal bidirectionnel.
- **Broker de messages (NATS, RabbitMQ, Kafka)** : meilleure durabilité et routage, mais composant supplémentaire non disponible dans l'environnement pédagogique ; Redis était déjà requis pour le rate limiting.
- **Sessions collantes sans Pub/Sub** : ne fonctionne pas si le producteur et la session sont sur des instances différentes.
- **WebSocket avec auth par en-tête/cookie au handshake** : plus propre, mais complexifie le client Angular et n'a pas été retenu.

## Conséquences

### Positives

- `chat_service` reste producteur d'événements sans connaître les sockets ; `community_service` reste seul gestionnaire des connexions.
- Redis Pub/Sub permet une diffusion multi-instances pour les événements de salon.
- Le protocole est simple et lisible (JSON), partagé par `shared_contracts`.

### Négatives / risques

- **État local non distribué** : `Target::UserId` et `DisconnectUser` n'atteignent que les sessions de l'instance qui reçoit l'appel ; `Target::GuildId` n'est pas implémenté (log seulement, `delivered=true`).
- **Présence non fiable en multi-session** : une seule clé par utilisateur ; la fermeture d'une session passe l'utilisateur `OFFLINE` même si d'autres sessions existent.
- **Pas de diffusion de présence** : l'événement `PresenceUpdate` existe mais n'est jamais émis ; le front poll toutes les 10 s.
- **Livraison au mieux** : pas d'outbox, pas de retry ; un événement peut être perdu si gRPC ou Redis échoue.
- **Listener Pub/Sub sans reconnexion** : une coupure Redis laisse l'instance sans diffusion jusqu'à redémarrage.
- **Sécurité WS** : un `IDENTIFY` répété peut changer l'utilisateur de la session ; `UNSUBSCRIBE` et `TYPING_START` ne revérifient pas les droits.
- Le contrat d'événements diffère entre `main` (PascalCase) et `objectif` (SCREAMING_SNAKE_CASE, champs enrichis) : voir RFC-005.
