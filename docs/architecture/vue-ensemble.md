# Architecture — vue d'ensemble

## 1. Contexte et objectif

Mario Chat est une messagerie temps réel organisée autour de **communautés**, **salons** et **messages**. Le dépôt est un monorepo :

- `back/` : workspace Cargo (édition Rust 2024) avec trois services et trois crates partagées ;
- `front/` : application Angular 22 ;
- `infrastructure/` : configuration PostgreSQL (script d'init) et Traefik (statique + dynamique) ;
- `compose.yaml` : orchestration Docker Compose de la pile complète.

## 2. Diagramme de conteneurs

```mermaid
flowchart LR
    User["Navigateur (Angular 22)"] -->|"HTTP :8080 /api/*"| Traefik["Traefik v3.2 (:8080)"]
    User -->|"WebSocket /ws"| Traefik

    Traefik -->|"/api/auth, /api/users"| Auth["auth_service :8081"]
    Traefik -->|"/api/communities, /api/channels, /api/invites"| Community["community_service :8082 + gRPC :50051"]
    Traefik -->|"regex /api/channels/{id}/(messages|read-state|unread-count)"| Chat["chat_service :8083"]
    Traefik -->|"/ws"| Community
    Traefik -->|"/*"| Front["front (nginx) :80"]

    Auth --> PG[(PostgreSQL 16\nidentity_db)]
    Community --> PG2[(PostgreSQL 16\ncommunity_db)]
    Chat --> PG3[(PostgreSQL 16\nmessaging_db)]

    Auth --> Redis[(Redis 7)]
    Community --> Redis
    Chat -.->|"gRPC x-internal-token"| Community
    Chat -->|"HTTP interne x-internal-token\nGET /internal/channels/.../permissions"| Community
    Community -->|"Redis Pub/Sub channel:{uuid}"| Redis
    Chat -->|"gRPC RealtimeService :50051"| Community
    Front -.->|"dépend du routage Traefik"| Traefik
```

### Ports

| Composant | Port conteneur | Exposition hôte (`compose.yaml` de `main`) |
|---|---|---|
| Traefik (HTTP) | 80 | `8080` |
| Traefik (dashboard API) | 8080 | `8090` (dashboard activé avec `api.insecure: true`) |
| `auth_service` | 8081 | `8081` |
| `community_service` HTTP | 8082 | `8082` |
| `community_service` gRPC | 50051 | non publié |
| `chat_service` | 8083 | `127.0.0.1:8083` |
| `frontend` (nginx) | 80 | non publié (passe par Traefik) |
| PostgreSQL | 5432 | `5432` (toutes interfaces hôte) |
| Redis | 6379 | `6379` (toutes interfaces hôte) |

## 3. Rôles des composants

### `auth_service`
- Inscription, connexion, rafraîchissement et déconnexion.
- Émission de JWT RS256 (`access_token`) et de refresh tokens opaques stockés hachés.
- Profils `/users/me` et `/users/{id}`.
- Rate limiting des échecs de connexion via Redis.

### `community_service`
- CRUD des communautés (suppression logique), annuaire public paginé, liste des communautés de l'utilisateur.
- Gestion des salons (types `discussion`/`announcement`, visibilités `standard`/`moderator_only`).
- Adhésion publique, adhésion par code d'invitation, rôles `owner`/`moderator`/`member`, exclusion.
- Endpoints internes de permissions appelés par `chat_service`.
- Serveur WebSocket `/ws` (protocole JSON `op`/`d`) + présence Redis.
- Serveur gRPC `realtime.v1.RealtimeService` (publication d'événements, présence, déconnexion).

### `chat_service`
- Historique paginé et création/suppression logique de messages.
- Vérification systématique des droits auprès de `community_service` (via HTTP interne).
- États de lecture monotones et compteurs de non-lus.
- Publication best-effort des événements `MessageCreate` / `MessageDelete` via gRPC vers `community_service`.

### `front` (Angular)
- Authentification (login/register), profil, espace de chat.
- Intercepteur HTTP qui ajoute le Bearer et tente un refresh unique sur 401.
- Client WebSocket avec handshake HELLO → IDENTIFY → READY, abonnements par salon, heartbeat.
- UI complète sur `main` : communautés, invitations, salons, messages, indicateur de saisie, non-lus, membres, rôles, présences, paramètres communauté/salon.

### Infrastructure
- **Traefik** route selon le préfixe et applique `stripPrefix(/api)` aux routers API (pas au WebSocket).
- **PostgreSQL** : une instance, trois rôles/bases créés par `infrastructure/postgres/init/01-create-databases.sh` (extension `pgcrypto`, révocation de `public`).
- **Redis** : persistance AOF, présence, rate limiting, Pub/Sub.

## 4. Flux principaux

### 4.1 Inscription / connexion / rafraîchissement

```mermaid
sequenceDiagram
    participant B as Navigateur
    participant T as Traefik
    participant A as auth_service
    participant DB as identity_db
    participant R as Redis

    B->>T: POST /api/auth/login
    T->>A: POST /auth/login (strip /api)
    A->>R: GET auth:login_attempts:{email}
    A->>DB: SELECT users WHERE email
    A->>A: Vérifie Argon2id
    A->>DB: INSERT refresh_tokens (hash SHA-256)
    A-->>B: 200 {access_token, refresh_token, token_type, expires_in, user}
    B->>T: POST /api/auth/refresh {refresh_token}
    T->>A: POST /auth/refresh
    A->>DB: SELECT refresh token valide
    A->>DB: UPDATE revoked_at
    A->>DB: INSERT nouveau refresh token
    A-->>B: 200 nouveaux jetons
```

### 4.2 Envoi d'un message et diffusion temps réel

```mermaid
sequenceDiagram
    participant B as Navigateur (Angular)
    participant T as Traefik
    participant C as chat_service
    participant K as community_service HTTP
    participant M as community_service gRPC
    participant R as Redis Pub/Sub
    participant W as WebSocket sessions

    B->>T: POST /api/channels/{id}/messages
    T->>C: POST /channels/{id}/messages
    C->>K: GET /internal/channels/{id}/permissions/{user_id} (x-internal-token)
    K-->>C: {can_read, can_post, can_moderate_messages, ...}
    C->>C: INSERT messages (messaging_db)
    C->>M: PublishEvent(channel_id, payload_json)
    M->>R: PUBLISH channel:{id} {"event": ...}
    M-->>C: delivered=true
    C-->>B: 201 Message
    R-->>M: message channel:{id}
    M->>W: DISPATCH aux sessions locales abonnées au salon
```

### 4.3 Abonnement WebSocket

```mermaid
sequenceDiagram
    participant B as Navigateur
    participant W as community_service /ws
    participant DB as community_db
    participant R as Redis

    B->>W: WS /ws
    W-->>B: HELLO {heartbeat_interval_ms: 30000}
    B->>W: IDENTIFY {token}
    W->>W: Validation JWT RS256
    W->>R: SET presence:{user} EX 45
    W-->>B: READY {user_id}
    B->>W: SUBSCRIBE {channel_id}
    W->>DB: Vérifie salon + communauté + rôle
    alt autorisé
        W->>W: Ajoute session aux abonnés locaux
    else refusé
        W-->>B: ERROR "Accès refusé à ce salon"
    end
```

## 5. Routage Traefik

Configuration dynamique : `infrastructure/traefik/dynamic/routes.yaml` (lue par le provider fichier). Tous les routers sont sur l'entrypoint `web` (:80 conteneur, publié sur `8080`).

| Router | Règle | Priorité | Middleware | Service |
|---|---|---|---|---|
| `auth-api` | `PathPrefix(/api/auth) \|\| PathPrefix(/api/users/)` | 100 | `strip-api-prefix` | `auth_service:8081` |
| `chat-messages-api` | `PathRegexp(^/api/channels/[^/]+/(messages\|read-state\|unread-count)(/\|$))` | 200 | `strip-api-prefix` | `chat_service:8083` |
| `community-api` | `PathPrefix(/api/communities) \|\| PathPrefix(/api/channels) \|\| PathPrefix(/api/invites)` | 100 | `strip-api-prefix` | `community_service:8082` |
| `community-ws` | `PathPrefix(/ws)` | 150 | *aucun* (le chemin `/ws` est attendu tel quel) | `community_service:8082` |
| `frontend` | `PathPrefix(/)` | 1 | *aucun* | `frontend:80` |

Conséquences :
- Le préfixe `/api` est retiré avant transmission aux services.
- `DELETE /api/channels/{id}/messages/{mid}` et les routes `read-state`/`unread-count` sont routés vers `chat_service` grâce à la priorité 200.
- `GET /api/channels/{id}` ou `PATCH /api/channels/{id}` sont routés vers `community_service`.
- Le router `auth-api` exige `/api/users/` avec slash final ; `/api/users/me` et `/api/users/{uuid}` correspondent.
- Le dashboard Traefik n'est pas routé par `routes.yaml` dans `main` : il est exposé directement par `api.insecure: true` sur le port conteneur 8080, publié sur `8090`.

## 6. Déploiement local (Compose)

Voir le détail dans [`../specifications/infrastructure.md`](../specifications/infrastructure.md) et [`../ops/exploitation-locale.md`](../ops/exploitation-locale.md). Points structurants :

- `docker compose up --build` démarre 7 services sur le réseau bridge `mario_net`.
- `community_service` et `chat_service` exigent une variable `INTERNAL_SERVICE_TOKEN` non vide (`${INTERNAL_SERVICE_TOKEN:?...}`) ; `auth_service` exige les clés PEM JWT via l'environnement.
- `chat_service` attend `community_service` en état `healthy` (`/ready`), qui attend PostgreSQL et Redis en santé.
- `auth_service` n'a pas de healthcheck Compose sur `main` et n'a pas de `/ready`.
- Le frontend est un build multi-étapes Node 22 → nginx ; `nginx.conf` sert la SPA avec repli `/index.html`, sans proxy API (tout passe par Traefik).

## 7. Limites d'architecture visibles sur `main`

- **Pas de bus d'événements inter-instances pour la présence** : la présence est dans Redis, mais les mises à jour ne sont pas diffusées en WebSocket ; le front la poll toutes les 10 s.
- **État de connexion WebSocket en mémoire par instance** (`ConnectionHub` DashMap) : un `DisconnectUser` ou un `Target::UserId` gRPC n'atteint que les sessions de l'instance qui reçoit l'appel ; le Pub/Sub Redis ne synchronise que les événements de salon.
- **Couplage HTTP synchrone** entre `chat_service` et `community_service` pour chaque opération de message (latence et disponibilité liées).
- **Aucune clé étrangère inter-bases** : l'intégrité référentielle communautés/salons/utilisateurs/messages est applicative.
- **Observabilité hétérogène** : `community_service` utilise `OTLP_ENDPOINT`, `chat_service` utilise `OTEL_EXPORTER_OTLP_ENDPOINT`, `auth_service` n'initialise pas OpenTelemetry ; aucune propagation de trace effective (`trace_parent` vide).
