# Architecture — Security

This document describes mechanisms present on `main`, trust boundaries and known limitations/risks. It is not a substitute for an audit.

## 1. Trust Boundaries

```mermaid
flowchart TB
    subgraph Public["Public zone (browser)"]
        Browser["SPA Angular\nlocalStorage: access + refresh tokens"]
    end
    subgraph Edge["Gateway"]
        Traefik["Traefik :8080\n(strip /api)"]
        Dash["Dashboard Traefik :8090\napi.insecure=true"]
    end
    subgraph Services["Docker network mario_net"]
        Auth["auth_service :8081"]
        Comm["community_service :8082 / gRPC :50051"]
        Chat["chat_service :8083"]
    end
    subgraph Data["Data"]
        PG[(PostgreSQL\n3 databases)]
        Redis[(Redis)]
    end

    Browser -->|"Bearer JWT / refresh token in JSON"| Traefik
    Traefik --> Auth
    Traefik --> Comm
    Traefik --> Chat
    Traefik -.->|"/ws"| Comm
    Dash -.->|"direct unauthenticated access"| Traefik
    Auth --> PG
    Comm --> PG
    Chat --> PG
    Auth --> Redis
    Comm --> Redis
    Chat -->|"HTTP + gRPC\nx-internal-token"| Comm
```

- `/internal/*` and gRPC are not exposed through Traefik. They are reachable via Docker networking or published service ports (community `8082` and auth `8081` on `main`).
- Traefik dashboard exposed without authentication on `8090` (`api.insecure: true`).

## 2. Authentication and Sessions (`auth_service`)

### 2.1 Passwords
- `Argon2::default()` (Argon2id, random salt per hash, PHC `$argon2id$...`).
- Registration: nonempty email ≤255 bytes containing `@` and `.`, trimmed username 3..50 bytes, password 8..128 bytes; no complexity policy.
- `PATCH /users/me` changes username (same rules) and avatar key (nonempty, ≤100 bytes), not email/password.

### 2.2 Access JWT
- **RS256** header/signature (`Header::new(Algorithm::RS256)`), RSA PEM private key (`JWT_PRIVATE_KEY_PEM`).
- Claims `sub` (user UUID), `username`, `iss` (`JWT_ISSUER`, default `mario-chat-auth`), `aud` (`JWT_AUDIENCE`, default `mario-chat-services`), `iat`, `exp`.
- Lifetime `ACCESS_TOKEN_TTL_SECS` (900 s default), returned as `expires_in`.
- `shared_auth::JwtValidator` verifies RS256 signature, `exp`, `iss`, `aud`; requires `sub`, `exp`, `iss`, `aud`. `username` and `iat` deserialized but not required by validation.
- Auth extraction and issuance contain EC/ES256 fallback (`from_ec_pem`) inconsistent with mandatory RS256 header; nominal path is RS256. Remove dead path.

### 2.3 Refresh Tokens
- Random opaque 32 bytes from `rand::rng()`, hexadecimal (64 characters).
- Only hex SHA-256 stored in unique `refresh_tokens.token_hash`, plus user, expiry, revocation and creation timestamps.
- `REFRESH_TOKEN_TTL_DAYS` default seven days.
- Rotation: POST `/auth/refresh` with JSON token finds valid non-revoked token, sets `revoked_at = NOW()`, returns newly issued pair plus `token_type`, `expires_in`, `user`.
- JSON transport and frontend `localStorage`, not `HttpOnly` cookie (auth README historically incorrect).
- No reuse detection: rotated token rejected (401), no cascade revocation of token family.
- Race: lookup/revocation not in locked transaction; concurrent refreshes can issue two replacements. Use conditional `UPDATE ... WHERE token_hash = $1 AND revoked_at IS NULL RETURNING ...` or locked transaction.
- POST `/auth/logout` takes JSON `{refresh_token?}`; if nonempty, revoke by hash; returns 204. Axum requires JSON body even if field optional (`{}` allowed).

### 2.4 Login Rate Limiting
- Before credentials, `GET auth:login_attempts:{email}`; count ≥ `LOGIN_MAX_ATTEMPTS` (5) → 429 `RATE_LIMITED`.
- Unknown email/wrong password → `INCR`; first failure sets `EXPIRE LOGIN_WINDOW_SECS` (300 s).
- Successful login deletes key.
- Fail-open on Redis connection/read/write error. No register, refresh or logout rate limiting on `main`.

### 2.5 CORS (Auth)
- Hardcoded origins `http://localhost:4200`, `http://localhost:8080` in `main.rs`.
- Methods GET, POST, PUT, PATCH, DELETE, OPTIONS; headers `CONTENT_TYPE`, `AUTHORIZATION`, `ACCEPT`.
- Not environment-configurable on `main` (`objectif` adds `CORS_ALLOWED_ORIGINS`).

## 3. Business Authorization (`community_service`)

### 3.1 Roles and Rules

| Action | Non-member | `member` | `moderator` | `owner` |
|---|---|---|---|---|
| Public directory (`GET /communities`) | 401 without JWT; otherwise yes (public only) | Yes | Yes | Yes |
| Public community detail | 401 without JWT; otherwise yes | Yes | Yes | Yes |
| Private community detail | No (403) | Yes | Yes | Yes |
| Update/delete community | No | 403 | 403 | Yes |
| List channels | 403 | Yes except `moderator_only` | All | All |
| Create/update/delete channels | 403 | 403 | Yes | Yes |
| Join public | Yes if public, 201; 403 if private | Already member (409) | — | — |
| Join by code | Valid code; 404 otherwise, not 403 | Already member (409) | — | — |
| Leave | 404 if not member | Yes | Yes | No (400) |
| Regenerate invite | 403 | 403 | Yes | Yes; also works for public on `main` |
| List members | 403 | Yes | Yes | Yes |
| Change role | 403 | 403 | 403 | Yes, target not self and new role not owner |
| Kick member | 403 | 403 | `member` only | `moderator` or `member` |

### 3.2 Channel Permissions Calculated by Community

Internal `GET /internal/channels/{channel_id}/permissions/{user_id}` protected by `x-internal-token`:

```text
is_member = existing membership (active channel and community)
is_staff  = role ∈ {owner, moderator}
can_read  = is_member && (visibility == standard || is_staff)
can_post  = can_read && (channel_type == discussion || is_staff)
can_moderate_messages = is_staff
```

- `moderator_only` invisible to ordinary member and denies `can_read`.
- `announcement` readable by all members; only owner/moderator can post.
- Staff can moderate messages even in standard discussion channels; delete others' messages through chat.

### 3.3 Role Enforcement for Channels and Messages
- Chat stores no roles; every message/read-state/unread request calls internal permissions.
- DELETE message requires `can_read`; author or user with `can_moderate_messages` may soft-delete.
- GET history, GET/PUT read state, GET unread count require `can_read`; POST message requires `can_post`.
- WS `SUBSCRIBE` checks active channel/community and membership or staff for restricted channel. `TYPING_START` requires existing session subscription.

### 3.4 Internal Tokens
- Community and chat share `INTERNAL_SERVICE_TOKEN`, required nonempty by Compose/chat config; community reads environment.
- Internal HTTP header `x-internal-token`, constant-time `constant_time_eq`; expected token read **per request** by community middleware.
- gRPC metadata `x-internal-token`, `InternalTokenInterceptor` reads expected token **at startup**. Empty token rejects all calls with warning; chat supplies the token.
- Auth does not participate in internal calls.

## 4. WebSocket Security
- Handshake has no auth header: server `HELLO`, client `IDENTIFY {token}` within 45 s heartbeat timeout; text/Ping/Pong frames reset timeout.
- On `main`, repeated identification can change session user (`current_user_id`, `hub.set_user`); `objectif` prohibits this.
- `UNSUBSCRIBE` removes local subscription without identity or membership check.
- `PRESENCE_UPDATE` requires identification, no additional role check.
- Closing sets Offline and deletes Redis key even with other tabs/instances active; no session counting.

## 5. Risks and Hardening Opportunities (`main`)

| Topic | Code observation | Recommendation |
|---|---|---|
| Token storage | Access/refresh in `localStorage`, XSS exposure | Consider `HttpOnly`/`Secure`/`SameSite` cookies or strict CSP and injection prevention |
| Refresh | No reuse detection, non-atomic rotation | Transaction/conditional UPDATE and family revocation |
| Rate limiting | Login only, fail-open, per email | IP and register/refresh limits; configurable failure policy |
| Email validation | Naive `@`/`.` check | Stronger validation or email verification |
| CORS | Hardcoded auth origins; no community/chat CORS | Environment configuration for direct access; same-origin gateway in production |
| Traefik dashboard | Insecure, host 8090 without auth | `insecure: false` + basic-auth router as in `objectif` |
| DB/Redis | 5432/6379 exposed on all interfaces | Loopback or unpublish, as in `objectif` |
| Secrets | PEM/internal token in `.env`; example empty token and mismatched audience | Real template and generation, align issuer/audience |
| Published services | Auth and community cleartext HTTP | Production only exposes TLS gateway |
| JWT fallback | Inconsistent ES256 | Remove dead code or standardize algorithm |
| WebSocket | Re-identification, multi-session presence, no Pub/Sub reconnect | See [real-time architecture](temps-reel.md) |
| Internal errors | `AppError::Internal` hides details; Axum JSON/UUID rejections differ from ProblemDetails | Unify error formats |
