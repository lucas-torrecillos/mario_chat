# Community Service (`community_service`)

Microservice Rust (`Axum` + `SQLx` + `Redis` + `Tonic`) de **marioChat** assurant la gestion des communautés, des membres, des invitations et des canaux, ainsi que la couche temps réel (WebSockets, présence utilisateur, diffusion Redis Pub/Sub et serveur gRPC `RealtimeService`).

## Architecture générale

Au démarrage (`src/main.rs`), le service initialise :
- **La télémétrie** : export OpenTelemetry si `OTLP_ENDPOINT` est renseigné, sinon logs JSON structurés sur `stdout` via `tracing` (`info` par défaut).
- **La configuration et l'authentification JWT** : lecture des variables d'environnement (`Config::from_env()`) et instanciation de `JwtValidator` (`shared_auth`) pour vérifier les jetons d'accès.
- **La base de données PostgreSQL** : ouverture d'un pool `PgPool` (`max_connections = 10`) et exécution automatique des migrations SQLx embarquées (`./migrations`).
- **La couche temps réel & Redis** :
  - `ConnectionHub` (`src/ws/mod.rs`) : registre en mémoire (`DashMap`) des sessions WebSocket actives (`session_id -> ClientSession`) et des abonnements par salon (`channel_id -> HashSet<session_id>`).
  - `PresenceManager` (`src/presence/mod.rs`) : suivi des statuts (`online`, `idle`, `dnd`, `offline`) stockés dans Redis sous la clé `presence:{user_id}` avec un TTL de `45` secondes, renouvelé à chaque `HEARTBEAT`.
  - `PubSubBus` et `run_pubsub_listener` (`src/pubsub/mod.rs`) : publication et écoute (`psubscribe` sur `channel:*`) des événements temps réel afin de diffuser aux clients connectés sur le hub local.
- **Le serveur gRPC (`RealtimeService`)** : démarré en tâche asynchrone sur `GRPC_ADDR` (par défaut `0.0.0.0:50051`), protégé par l'intercepteur vérifiant l'en-tête `x-internal-token` en comparaison à temps constant.
- **Le serveur HTTP (Axum)** : écoute sur `HOST:PORT` (par défaut `0.0.0.0:8082`) avec arrêt gracieux sur `SIGINT` / `SIGTERM`.

## Modèle de données (`migrations/0001_init_community_schema.sql`)

### Énumérations SQL
- `community_role` : `owner`, `moderator`, `member`
- `channel_type` : `discussion`, `announcement`
- `channel_visibility` : `standard`, `moderator_only`

### Tables
- **`communities`** :
  - `id` (`UUID`, PK, `gen_random_uuid()`)
  - `name` (`VARCHAR(100)`, non vide après `trim`, entre 2 et 100 caractères)
  - `description` (`TEXT`, défaut `''`, max 1000 caractères)
  - `icon_key` (`VARCHAR(64)`, défaut `'mushroom'`)
  - `is_public` (`BOOLEAN`, défaut `TRUE`)
  - `invite_code` (`VARCHAR(16)`, unique, nullable)
  - `owner_id` (`UUID`, non nul)
  - `created_at`, `updated_at`, `deleted_at` (`TIMESTAMPTZ`, suppression logique via `deleted_at`)
  - Index partiel `idx_communities_public_active` sur `(created_at DESC, id DESC)` où `is_public = TRUE AND deleted_at IS NULL`.
- **`community_members`** :
  - Clé primaire composite `(community_id, user_id)` avec `ON DELETE CASCADE` vers `communities(id)`
  - `role` (`community_role`, défaut `'member'`)
  - `joined_at` (`TIMESTAMPTZ`, défaut `now()`)
  - Index `idx_community_members_user_id` sur `(user_id, joined_at DESC)`.
- **`channels`** :
  - `id` (`UUID`, PK, `gen_random_uuid()`)
  - `community_id` (`UUID`, FK vers `communities(id)` en `ON DELETE CASCADE`)
  - `name` (`VARCHAR(64)`, minuscules alphanumériques et tirets `^[a-z0-9][a-z0-9-]{0,62}[a-z0-9]?$`)
  - `channel_type` (`channel_type`, défaut `'discussion'`)
  - `visibility` (`channel_visibility`, défaut `'standard'`)
  - `position` (`INTEGER`, défaut `0`)
  - `created_at`, `updated_at`, `deleted_at` (`TIMESTAMPTZ`)
  - Index unique `uq_channels_community_name_active` sur `(community_id, name)` où `deleted_at IS NULL`.
  - Index `idx_channels_community_order` sur `(community_id, position ASC, created_at ASC)` où `deleted_at IS NULL`.

## Règles métier principales

- **Création de communauté** : valide le nom (2..100 caractères) et la description (<= 1000 caractères), génère un `invite_code` sur 8 caractères majuscules si `is_public == false`, insère la communauté, ajoute le créateur avec le rôle `owner` dans `community_members` et crée un canal initial `general` (`discussion`, `standard`, position `0`) dans une transaction SQL.
- **Annuaire public et pagination** : `GET /communities` supporte `cursor` (format `<rfc3339_timestamp>|<uuid>`) et `limit` (défaut `20`, borné entre `1` et `50`), renvoyant `{ items, next_cursor }`.
- **Gestion des membres et rôles** :
  - Rejoindre une communauté publique (`POST /communities/{id}/join`) ou privée via code (`POST /invites/{code}/join`, normalisé en majuscules) ajoute le membre avec le rôle `member` (ou renvoie `409 Conflict` s'il est déjà membre).
  - Le `owner` ne peut pas quitter la communauté (`leave` refusé) sans la supprimer ; il peut promouvoir/rétrograder entre `moderator` et `member` (sans modifier le rôle `owner` ni se cibler lui-même).
  - L'exclusion (`kick_member`) autorise le `owner` à retirer `moderator` ou `member`, et un `moderator` uniquement à retirer `member`.
- **Canaux et permissions** :
  - Seuls `owner` et `moderator` (`require_staff`) peuvent créer, modifier ou supprimer des canaux.
  - Les canaux `moderator_only` sont masqués lors du listage pour les simples `member`.
  - `check_permissions` calcule `is_member`, `role`, `can_read` (membre actif + standard ou staff), `can_post` (`can_read` + discussion ou staff) et `can_moderate_messages` (staff).

## Endpoints HTTP

Les erreurs applicatives (`AppError`) sont sérialisées au format `ProblemDetails` (`type`, `title`, `status`, `detail`) avec des URLs d'erreur sous `https://mario-chat.local/errors/...`.

### Santé et WebSocket
- `GET /health` : renvoie `200 OK` (`Community Service is alive`).
- `GET /ready` : exécute `SELECT 1` sur PostgreSQL et `PING` (`PONG`) sur Redis ; renvoie `503 Service Unavailable` en cas d'indisponibilité.
- `GET /ws` : mise à niveau WebSocket (`ws_handler`).

### Communautés (`src/api/communities.rs` — JWT `Authorization: Bearer <token>`)
- `POST /communities` : crée une communauté (`201 Created`).
- `GET /communities` : liste le répertoire des communautés publiques paginé.
- `GET /communities/me` et `GET /communities/mine` : liste les communautés de l'utilisateur authentifié avec son rôle.
- `GET /communities/{id}` : récupère une communauté.
- `PATCH /communities/{id}` : met à jour une communauté (réservé au propriétaire).
- `DELETE /communities/{id}` : supprime une communauté (`204 No Content`).

### Membres et invitations (`src/api/members.rs` — JWT `Authorization: Bearer <token>`)
- `POST /communities/{id}/join` : rejoint une communauté publique (`201 Created`).
- `POST /invites/{code}/join` : rejoint une communauté via un code d'invitation (`201 Created`).
- `DELETE /communities/{id}/leave` : quitte une communauté (`204 No Content`).
- `POST /communities/{id}/invite/regenerate` : régénère le code d'invitation (réservé à `owner` / `moderator`).
- `GET /communities/{id}/members` : liste les membres d'une communauté (réservé aux membres).
- `PATCH /communities/{id}/members/{user_id}/role` : met à jour le rôle d'un membre.
- `DELETE /communities/{id}/members/{user_id}` : exclut un membre (`204 No Content`).

### Canaux (`src/api/channels.rs` — JWT `Authorization: Bearer <token>`)
- `GET /communities/{community_id}/channels` : liste les canaux accessibles à l'utilisateur.
- `POST /communities/{community_id}/channels` : crée un canal (`201 Created`).
- `PATCH /channels/{id}` : met à jour un canal.
- `DELETE /channels/{id}` : supprime logiquement un canal (`204 No Content`).

### Routes internes (`src/api.rs` & `src/api/internal.rs` — protégées par `x-internal-token`)
- `GET /internal/communities/{community_id}/members/{user_id}` : retourne `{ "is_member": bool, "role": CommunityRole | null }` si la communauté n'est pas supprimée (`deleted_at IS NULL`).
- `GET /internal/channels/{channel_id}/permissions/{user_id}` : retourne `ChannelPermissionsResponse`.

## Protocole WebSocket (`/ws`) et gRPC (`RealtimeService`)

### Messages WebSocket (`src/ws/protocol.rs` & `src/ws/session.rs`)
- **Serveur -> Client** :
  - `HELLO` : `{ "op": "HELLO", "d": { "heartbeat_interval_ms": 30000 } }` envoyé dès la connexion.
  - `HEARTBEAT_ACK` : accusé de réception d'un `HEARTBEAT`.
  - `READY` : `{ "op": "READY", "d": { "user_id": "<uuid>" } }` après authentification JWT réussie.
  - `DISPATCH` : diffusion d'un `RealtimeEvent` (et `extra` optionnel).
  - `ERROR` : `{ "op": "ERROR", "d": { "message": "..." } }`.
- **Client -> Serveur** :
  - `IDENTIFY` : `{ "op": "IDENTIFY", "d": { "token": "<jwt>" } }` — valide le JWT, associe `user_id` à la session et passe la présence à `Online`.
  - `HEARTBEAT` : `{ "op": "HEARTBEAT" }` — renouvelle le TTL Redis de présence et répond `HEARTBEAT_ACK`. (Un délai de `45` secondes sans activité entraîne la fermeture de la session.)
  - `SUBSCRIBE` / `UNSUBSCRIBE` : `{ "op": "SUBSCRIBE" | "UNSUBSCRIBE", "d": { "channel_id": "<uuid>" } }` — vérifie l'appartenance à la communauté et la visibilité du salon (`standard` ou `moderator_only` pour `owner`/`moderator`) avant d'abonner la session.
  - `PRESENCE_UPDATE` : `{ "op": "PRESENCE_UPDATE", "d": { "status": "..." } }`.
  - `TYPING_START` : `{ "op": "TYPING_START", "d": { "channel_id": "<uuid>" } }` — exige une session authentifiée et abonnée au salon.

### RPC gRPC (`src/grpc/mod.rs`)
Le service Tonic `RealtimeServiceServer` (avec métadonnée `x-internal-token`) expose :
- `PublishEvent` : désérialise `payload_json` en `RealtimeEvent` et publie sur Redis Pub/Sub (`channel:{channel_id}`) ou pousse directement vers les sessions actives d'un `user_id`.
- `GetPresences` : récupère l'état de présence courant depuis Redis pour une liste d'`user_id` (retourne `Offline` si absent).
- `DisconnectUser` : ferme les sessions WebSocket actives d'un `user_id` sur le `ConnectionHub` local et retourne `sessions_closed`.

## Variables d'environnement

| Variable | Description | Défaut / Statut |
| --- | --- | --- |
| `HOST` | Adresse d'écoute HTTP Axum | `0.0.0.0` |
| `PORT` | Port d'écoute HTTP Axum | `8082` |
| `GRPC_ADDR` | Adresse d'écoute gRPC Tonic | `0.0.0.0:50051` |
| `DATABASE_URL` | URL PostgreSQL (`community_db`) | Requis (`Config::from_env()`) |
| `REDIS_URL` | URL de connexion Redis | `redis://127.0.0.1:6379` |
| `JWT_PUBLIC_KEY_PEM` | Clé publique PEM pour valider les JWT | Requis (`Config::from_env()`) |
| `JWT_ISSUER` | Émetteur JWT attendu | `mario-chat-auth` |
| `JWT_AUDIENCE` | Audience JWT attendue | `mario-chat-services` |
| `INTERNAL_SERVICE_TOKEN` | Jeton partagé vérifié sur `/internal/*` et gRPC (`x-internal-token`) | Requis pour les appels internes |
| `OTLP_ENDPOINT` | Endpoint OpenTelemetry (optionnel) | Non défini (logs JSON stdout) |

## Développement et tests

Depuis `back/` :

```bash
# Démarrer le service
cargo run -p community_service

# Exécuter les tests unitaires
cargo test -p community_service