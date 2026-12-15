# Architecture — Overview

## 1. Context and Objective

Mario Chat is a real-time messaging application organized around **communities**, **channels** and **messages**. The repository is a monorepo:

- `back/`: Cargo workspace (Rust 2024 edition), three services and three shared crates;
- `front/`: Angular 22 application;
- `infrastructure/`: PostgreSQL initialization and static/dynamic Traefik configuration;
- `compose.yaml`: Docker Compose orchestration of the complete stack.

## 2. Container Diagram

```mermaid
flowchart LR
    User["Browser (Angular 22)"] -->|"HTTP :8080 /api/*"| Traefik["Traefik v3.2 (:8080)"]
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
    Chat -->|"Internal HTTP x-internal-token\nGET /internal/channels/.../permissions"| Community
    Community -->|"Redis Pub/Sub channel:{uuid}"| Redis
    Chat -->|"gRPC RealtimeService :50051"| Community
    Front -.->|"depends on Traefik routing"| Traefik
```

### Ports

| Component | Container port | Host exposure (`main` Compose) |
|---|---|---|
| Traefik HTTP | 80 | `8080` |
| Traefik API/dashboard | 8080 | `8090` (`api.insecure: true`) |
| `auth_service` | 8081 | `8081` |
| `community_service` HTTP | 8082 | `8082` |
| `community_service` gRPC | 50051 | Not published |
| `chat_service` | 8083 | `127.0.0.1:8083` |
| `frontend` (nginx) | 80 | Not published; via Traefik |
| PostgreSQL | 5432 | `5432` (all host interfaces) |
| Redis | 6379 | `6379` (all host interfaces) |

## 3. Component Responsibilities

### `auth_service`
- Registration, login, refresh and logout.
- RS256 JWT issuance (`access_token`) and opaque hashed refresh tokens.
- Profiles `/users/me` and `/users/{id}`.
- Redis rate limiting of failed login attempts.

### `community_service`
- Community CRUD (soft deletion), paginated public directory and user community list.
- Channel management (`discussion`/`announcement`, `standard`/`moderator_only`).
- Public join, invitation-code join, `owner`/`moderator`/`member` roles and kicking.
- Internal permission endpoints for `chat_service`.
- WebSocket `/ws` (JSON `op`/`d`) and Redis presence.
- gRPC `realtime.v1.RealtimeService` (event publication, presence, disconnect).

### `chat_service`
- Paginated history, message creation and soft deletion.
- Permission verification for every operation via internal HTTP to community.
- Monotonic read states and unread counts.
- Best-effort `MessageCreate` / `MessageDelete` publication via gRPC to community.

### `front` (Angular)
- Login/register, profile and chat workspace.
- HTTP interceptor adds Bearer token and attempts a single refresh on 401.
- WebSocket HELLO → IDENTIFY → READY handshake, channel subscriptions and heartbeat.
- UI on `main`: communities, invites, channels, messages, typing, unread counts, members, roles, presence, community/channel settings.

### Infrastructure
- **Traefik** routes by prefix and strips `/api` for API routers (not WebSocket).
- **PostgreSQL**: one instance; three roles/databases initialized by `infrastructure/postgres/init/01-create-databases.sh` (`pgcrypto`, revoke `public`).
- **Redis**: AOF persistence, presence, rate limiting, Pub/Sub.

## 4. Main Flows

### 4.1 Registration / Login / Refresh

```mermaid
sequenceDiagram
    participant B as Browser
    participant T as Traefik
    participant A as auth_service
    participant DB as identity_db
    participant R as Redis

    B->>T: POST /api/auth/login
    T->>A: POST /auth/login (strip /api)
    A->>R: GET auth:login_attempts:{email}
    A->>DB: SELECT users WHERE email
    A->>A: Verify Argon2id
    A->>DB: INSERT refresh_tokens (hash SHA-256)
    A-->>B: 200 {access_token, refresh_token, token_type, expires_in, user}
    B->>T: POST /api/auth/refresh {refresh_token}
    T->>A: POST /auth/refresh
    A->>DB: SELECT valid refresh token
    A->>DB: UPDATE revoked_at
    A->>DB: INSERT new refresh token
    A-->>B: 200 new tokens
```

### 4.2 Sending a Message and Real-time Distribution

```mermaid
sequenceDiagram
    participant B as Browser (Angular)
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
    M->>W: DISPATCH to local subscribed sessions
```

### 4.3 WebSocket Subscription

```mermaid
sequenceDiagram
    participant B as Browser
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
    W->>DB: Check channel + community + role
    alt Allowed
        W->>W: Add session to local subscribers
    else Denied
        W-->>B: ERROR "Access denied to this channel"
    end
```

## 5. Traefik Routing

Dynamic configuration: `infrastructure/traefik/dynamic/routes.yaml` (file provider). All routers use the `web` entrypoint (container :80, host `8080`).

| Router | Rule | Priority | Middleware | Service |
|---|---|---|---|---|
| `auth-api` | `PathPrefix(/api/auth) \|\| PathPrefix(/api/users/)` | 100 | `strip-api-prefix` | `auth_service:8081` |
| `chat-messages-api` | `PathRegexp(^/api/channels/[^/]+/(messages\|read-state\|unread-count)(/\|$))` | 200 | `strip-api-prefix` | `chat_service:8083` |
| `community-api` | `PathPrefix(/api/communities) \|\| PathPrefix(/api/channels) \|\| PathPrefix(/api/invites)` | 100 | `strip-api-prefix` | `community_service:8082` |
| `community-ws` | `PathPrefix(/ws)` | 150 | None (`/ws` unchanged) | `community_service:8082` |
| `frontend` | `PathPrefix(/)` | 1 | None | `frontend:80` |

Consequences:
- `/api` is removed before forwarding.
- DELETE message, read-state and unread-count routes reach chat because of priority 200.
- GET/PATCH `/api/channels/{id}` reaches community.
- `auth-api` requires the slash after `/api/users/`; `/api/users/me` and `/api/users/{uuid}` match.
- Dashboard is not routed by `routes.yaml` on `main`: `api.insecure: true` exposes container 8080 on host 8090.

## 6. Local Deployment (Compose)

See [infrastructure](../specifications/infrastructure.md) and [local operations](../ops/exploitation-locale.md).

- `docker compose up --build` starts seven services on the `mario_net` bridge network.
- Community/chat require nonempty `INTERNAL_SERVICE_TOKEN` (`${INTERNAL_SERVICE_TOKEN:?...}`); auth requires JWT PEM keys through environment variables.
- Chat waits for healthy community (`/ready`), which waits for healthy PostgreSQL and Redis.
- Auth has no Compose healthcheck or `/ready` on `main`.
- Multistage frontend build: Node 22 → nginx. `nginx.conf` serves SPA with `/index.html` fallback and no API proxy; Traefik handles routing.

## 7. Architectural Limitations on `main`

- Presence stored in Redis but not broadcast over WS; frontend polls every 10 s.
- WebSocket `ConnectionHub` is in-memory per instance: gRPC `DisconnectUser` and `Target::UserId` reach local sessions only; Redis Pub/Sub synchronizes channel events only.
- Synchronous chat→community HTTP for every message operation couples latency and availability.
- No cross-database FKs: referential integrity of communities/channels/users/messages is application-managed.
- Heterogeneous observability: community `OTLP_ENDPOINT`, chat `OTEL_EXPORTER_OTLP_ENDPOINT`, auth no OpenTelemetry; no effective trace propagation (`trace_parent` empty).
