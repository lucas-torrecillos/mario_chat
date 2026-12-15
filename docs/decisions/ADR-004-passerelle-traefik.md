# ADR-004 — Single Traefik gateway

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

The application exposes several HTTP services, a WebSocket endpoint and an Angular SPA. The browser should know only one origin (`http://localhost:8080` locally) to avoid CORS issues and hide internal topology. Requests to `/api/channels/{id}/messages*` must reach `chat_service` without capturing other `/api/channels/*` routes belonging to `community_service`.

## Decision

- Deploy **Traefik v3.2** as the single HTTP gateway on the `web` entrypoint (container :80, published on `8080`).
- Configure routers in a **dynamic file** (`infrastructure/traefik/dynamic/routes.yaml`) read by the `file` provider:
  - `auth-api` (priority 100): `/api/auth` or `/api/users/` → `auth_service:8081`, middleware `stripPrefix /api`;
  - `chat-messages-api` (priority **200**): regex `^/api/channels/[^/]+/(messages|read-state|unread-count)(/|$)` → `chat_service:8083`, `stripPrefix /api`;
  - `community-api` (priority 100): `/api/communities`, `/api/channels`, `/api/invites` → `community_service:8082`, `stripPrefix /api`;
  - `community-ws` (priority 150): `/ws` → `community_service:8082`, **without** `stripPrefix`;
  - `frontend` (priority 1): `/` → `frontend:80`, no middleware.
- Serve the SPA via nginx with fallback `try_files $uri $uri/ /index.html`.
- Enable the Traefik dashboard (`api.dashboard: true`, `api.insecure: true`) and publish it on `8090` through `TRAEFIK_DASHBOARD_PORT` on `main`.

## Alternatives Considered

- **nginx as sole reverse proxy**: already serves the SPA, but offers less rich dynamic configuration and metrics; Traefik was chosen for Docker integration and its dashboard.
- **Docker-label routing**: more idiomatic Traefik, but dynamic YAML was preferred for readability and review.
- **Single `/api` route to an aggregator**: adds an unnecessary component and failure point.
- **Direct exposure of each service**: CORS issues, multiple frontend URLs and a larger attack surface.

## Consequences

### Positive

- One public origin; the frontend uses relative `/api` URLs and the current origin for `/ws`.
- Priority 200 cleanly separates chat and community routes that both use `/api/channels`.
- `/api` is stripped before forwarding, allowing direct use of native service routes.

### Negative / Risks

- **Unprotected dashboard on `main`**: `api.insecure: true` and host port `8090` exposed without authentication. `objectif` uses `api.insecure: false` and a `Host(dashboard.localhost)` router with `basicAuth` (`users.htpasswd`).
- **Trailing-slash-sensitive `auth-api` rule**: `PathPrefix(/api/users/)` does not match `/api/users` without a slash. Current `/users/me` and `/users/{uuid}` routes work, but a future `/api/users` route would be misrouted.
- **Fragile chat regex**: any new `chat_service` route must be added to the regex and priority-200 router, or it falls through to `community_service`.
- No TLS or HTTPS redirection in local configuration; required for a real deployment.
- `objectif` also restricts network exposure (only the gateway published, PostgreSQL/Redis bound to `127.0.0.1`, service ports unpublished), unlike `main`.
