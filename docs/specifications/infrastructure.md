# Infrastructure Specification

## Deployment topology

Docker Compose defines seven services on the `mario_net` bridge network. The current topology is intended for local development and demonstration, not high availability.

| Service | Image / build | Internal port | Default host port | Dependencies / health |
|---|---|---|---|---|
| `postgres` | `postgres:16-alpine` | 5432 | 5432 | `pg_isready`; persistent `postgres_data` |
| `redis` | `redis:7-alpine` | 6379 | 6379 | `redis-cli ping`; AOF, `redis_data` |
| `traefik` | `traefik:v3.2` | 80, 8080 | 8080, 8090 | Traefik ping on web entrypoint |
| `auth_service` | Rust Dockerfile | 8081 | 8081 | PostgreSQL and Redis healthy; no Compose healthcheck |
| `community_service` | Rust Dockerfile | 8082, 50051 (gRPC) | 8082 | PostgreSQL and Redis healthy; `/ready` |
| `chat_service` | Rust Dockerfile | 8083 | 127.0.0.1:8083 | PostgreSQL and Community healthy; `/health` |
| `frontend` | Node 22 build / Nginx | 80 | None | Served via Traefik; no Compose healthcheck |

Host ports are configurable through `.env`. PostgreSQL initializes three logical databases (`identity_db`, `community_db`, `messaging_db`) using the mounted initialization directory `infrastructure/postgres/init`; each Rust service runs its own migrations.

## Routing

Rules in `infrastructure/traefik/dynamic/routes.yaml` use the file provider with watching enabled. `/api` is stripped on HTTP API routes only.

| External path | Priority | Destination |
|---|---:|---|
| `/api/channels/{id}/messages`, `/read-state`, `/unread-count` (including subpaths) | 200 | `chat_service:8083` |
| `/ws` prefix | 150 | `community_service:8082` |
| `/api/auth` or `/api/users/` prefix | 100 | `auth_service:8081` |
| `/api/communities`, `/api/channels`, `/api/invites` prefixes | 100 | `community_service:8082` |
| All other paths | 1 | `frontend:80` |

Internal permission checks go directly from Chat to Community through HTTP; gRPC uses port 50051 inside the Docker network. Neither internal endpoint family is intentionally exposed by a dedicated gateway router. The frontend uses same-origin API and WebSocket URLs. Nginx serves the compiled Angular SPA and falls back to `index.html` for client routes.

## Configuration contract

| Setting | Consumer / requirement |
|---|---|
| Database credentials and names | PostgreSQL initialization and service-specific connection URLs |
| `JWT_PRIVATE_KEY_PEM` | Auth only; RSA signing key |
| `JWT_PUBLIC_KEY_PEM` | Auth, Community and Chat; matching verification key |
| `JWT_ISSUER`, `JWT_AUDIENCE` | Consistent across the three services |
| `INTERNAL_SERVICE_TOKEN` | Required by Compose for Community and Chat; same random value |
| `COMMUNITY_SERVICE_URL`, `REALTIME_SERVICE_URL` | Chat-to-Community HTTP and gRPC addresses, set by Compose |
| `REDIS_URL` | Auth and Community |
| `RUST_LOG` | Service log filtering |

Local development defaults are not production secrets. The deployment has one instance of each service and publishes infrastructure ports; restrict these in a production configuration. The gateway dashboard is insecure by design for local use. See [operations](../ops/exploitation-locale.md) and [security architecture](../architecture/securite.md).
