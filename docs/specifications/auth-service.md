# Specification — `auth_service`

- **Overall status**: Implemented (`main`) with limitations (see partial implementation and technical debt).
- **Sources**: `back/auth_service/src/*`, `back/auth_service/migrations/*`, `back/shared/auth/src/lib.rs`, `back/auth_service/Dockerfile`.
- **Related documents**: [RFC-001](../rfc/RFC-001-authentification-sessions-profil.md), [ADR-003](../decisions/ADR-003-jwt-rs256-et-refresh-rotatif.md), [ADR-009](../decisions/ADR-009-configuration-secrets-env.md), [data model](../architecture/modele-donnees.md), [security](../architecture/securite.md), [technical debt](../plans/ecarts-documentation-et-dette.md).

## 1. Role and Scope

`auth_service` manages user identity: registration, login, token issuance and rotation, logout, profile retrieval and updates. It owns `identity_db` and uses Redis to rate-limit failed logins. It signs RS256 access JWTs; other services verify them with the public key.

It **does not expose** a gRPC server despite reading `AUTH_GRPC_ADDR`.

## 2. Configuration

| Variable | Required | Code default | Actual usage |
|---|---|---|---|
| `DATABASE_URL` | Yes | — | PostgreSQL `identity_db`, max 10 connections |
| `REDIS_URL` | Yes | — | Rate-limiting Redis client |
| `JWT_PRIVATE_KEY_PEM` | Yes | — | Sign access tokens |
| `JWT_PUBLIC_KEY_PEM` | Yes | — | Verify access tokens on `/users/*` |
| `JWT_ISSUER` | No | `mario-chat-auth` | Issued/expected `iss` |
| `JWT_AUDIENCE` | No | `mario-chat-services` | Issued/expected `aud` |
| `AUTH_HTTP_ADDR` | No | `0.0.0.0:8080` | HTTP address; Compose forces `0.0.0.0:8081` |
| `AUTH_GRPC_ADDR` | No | `0.0.0.0:50051` | Read but unused |
| `ACCESS_TOKEN_TTL_SECS` | No | `900` | Access lifetime, seconds |
| `REFRESH_TOKEN_TTL_DAYS` | No | `7` | Refresh lifetime, days |
| `LOGIN_MAX_ATTEMPTS` | No | `5` | Failure threshold for 429 |
| `LOGIN_WINDOW_SECS` | No | `300` | Failure-count window, seconds |
| `RUST_LOG` | No | `info,auth_service=debug` | JSON log filter |

No `CORS_ALLOWED_ORIGINS` on `main`. Hardcoded CORS in `main.rs` permits only `http://localhost:4200` and `http://localhost:8080`; methods GET, POST, PUT, PATCH, DELETE, OPTIONS; headers Content-Type, Authorization, Accept.

### Partial / Designed but Not Delivered (`objectif`)

`objectif` adds configurable CORS, PEM file support (`*_FILE`, `JWT_PUBLIC_KEY_PATH` via `shared_auth::load_pem`), default 8081, `/ready` and graceful shutdown. These are not implemented on `main` in the source specification.

## 3. Data Model (`identity_db`)

### `users` Table

| Column | Type / constraint | Note |
|---|---|---|
| `id` | `UUID PRIMARY KEY DEFAULT gen_random_uuid()` | |
| `email` | `VARCHAR(255) NOT NULL UNIQUE` | Trimmed and lowercase |
| `username` | `VARCHAR(50) NOT NULL UNIQUE` | Trimmed |
| `password_hash` | `TEXT NOT NULL` | Argon2id PHC hash |
| `avatar_key` | `VARCHAR(100) NOT NULL DEFAULT 'mario_default'` | Arbitrary string on server |
| `created_at` / `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | |

### `refresh_tokens` Table

| Column | Type / constraint | Note |
|---|---|---|
| `id` | `UUID PRIMARY KEY` | |
| `user_id` | `UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE` | |
| `token_hash` | `VARCHAR(64) NOT NULL UNIQUE` | Hex SHA-256 of raw refresh token |
| `expires_at` | `TIMESTAMPTZ NOT NULL` | |
| `revoked_at` | `TIMESTAMPTZ NULL` | Set during rotation/logout |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | |

Raw refresh tokens are never stored in plaintext: 32 random bytes, encoded as 64 hex characters; only SHA-256 hash persists.

## 4. HTTP Endpoints

Traefik public prefixes `/api/auth/*` and `/api/users/*`; middleware `strip-api-prefix` removes `/api`. Direct service routes have no `/api` prefix.

### 4.1 `GET /health`

- **Auth**: None.
- **Response**: `200 {"status":"ok","service":"auth_service"}`.
- **Partial**: no PostgreSQL or Redis check, no `/ready` on `main`.

### 4.2 `POST /auth/register`

- **Auth**: None.
- **JSON body**:

```json
{
  "email": "mario@example.com",
  "username": "mario",
  "password": "example-password",
  "avatar_key": "Mario"
}
```

`avatar_key` is optional; missing or blank after trim uses `mario_default`. Registration does not validate avatar key against allowed values.

Validation before insertion, in order:
1. Email trimmed/lowercase, ≤255 bytes, contains `@` and `.`; otherwise `400 BAD_REQUEST`, `"bad request: invalid email"`.
2. Username trimmed, 3..50 bytes inclusive, no character whitelist; otherwise `400`, `"bad request: username must be between 3 and 50 characters"`.
3. Password 8..128 bytes inclusive; otherwise `400`, `"bad request: password must be between 8 and 128 characters"`.
4. Email/username uniqueness violation PostgreSQL `23505` → `409 CONFLICT`, `"email or username already exists"`.

Effect: Argon2id hash (`Argon2::default()`), user creation and immediate session issuance.

**Response**: `201 Created` + `AuthTokensResponse`:

```json
{
  "access_token": "<jwt>",
  "refresh_token": "<64 hex>",
  "token_type": "Bearer",
  "expires_in": 900,
  "user": {
    "id": "<uuid>",
    "email": "mario@example.com",
    "username": "mario",
    "avatar_key": "Mario",
    "created_at": "2026-...",
    "updated_at": "2026-..."
  }
}
```

### 4.3 `POST /auth/login`

- **Auth**: None.
- Body `{"email":"...","password":"..."}`.
- Normalize email (trim/lowercase); empty email/password → `401 INVALID_CREDENTIALS`, no rate counter increment.
- Redis rate limit: `attempts >= LOGIN_MAX_ATTEMPTS` → `429 RATE_LIMITED`, `"too many login attempts"`.
- Find email and verify Argon2 password; unknown email or wrong password increments failures and returns identical `401 INVALID_CREDENTIALS`, `"invalid credentials"`.
- Success deletes Redis counter and issues new token pair.
- **Response**: `200 OK` + `AuthTokensResponse` as registration.

### 4.4 `POST /auth/refresh`

- **Auth**: None; supplied refresh token is credential.
- Body `{"refresh_token":"<raw>"}`.
- Trim; blank → `401 UNAUTHORIZED`. Hash SHA-256; find record with `revoked_at IS NULL AND expires_at > NOW()`, else 401.
- Revoke existing record (`revoked_at = NOW()`), issue new access and refresh tokens and persist new refresh hash.
- **Response**: `200 OK` + `AuthTokensResponse`.
- **Partial**: rotation is non-atomic (lookup, revocation and issuance separate queries). No reuse detection; old token returns 401 without descendant revocation.

### 4.5 `POST /auth/logout`

- **Auth**: None; revokes supplied refresh token.
- Required JSON `{}` or `{"refresh_token":"..."}`; missing/invalid body rejected by Axum extractor (415/400/422 depending on cause).
- Present, nonblank trimmed token revoked by hash if active; otherwise no action.
- **Response**: `204 No Content` even for unknown, blank, revoked or missing token.
- Frontend sends refresh token, but current access JWT remains valid; no blacklist.

### 4.6 `GET /users/me`

- Required `Authorization: Bearer <access_token>`.
- Validate JWT public PEM, issuer and audience; load user by `sub`.
- **Response**: `200 OK` + `PublicUser`, same fields as `AuthTokensResponse.user`.
- `401 UNAUTHORIZED` for missing header, case-sensitive wrong `Bearer ` prefix, empty token, invalid signature/claims or expiry; `404 NOT_FOUND` if user no longer exists.

### 4.7 `PATCH /users/me`

- Same auth as GET.
- Body `{"username":"...","avatar_key":"..."}`; independently optional.
  - Username trimmed, 3..50 bytes; duplicate → `409 CONFLICT`.
  - Avatar trimmed, nonempty, ≤100 bytes; invalid → `400 BAD_REQUEST`, `"bad request: invalid avatar_key"`. No whitelist.
  - Empty object accepted, updates timestamp and returns unchanged user.
- **Response**: `200 OK` + `PublicUser`.
- Errors 400 validation, 401 token, 404 missing user, 409 username conflict.

### 4.8 `GET /users/{user_id}`

- Required Bearer JWT; any authenticated user may view another public profile.
- Path UUID must be valid; otherwise Axum extractor rejection.
- **Response**: `200 OK` + `UserProfile` (`id`, `username`, `avatar_key`).
- 401 invalid/missing token; 404 unknown user.

## 5. Error Format

Business and auth errors use uniform JSON:

```json
{ "error": "CODE", "message": "text" }
```

| HTTP | `error` | `message` (`AuthError` Display) | Case |
|---|---|---|---|
| 400 | `BAD_REQUEST` | `bad request: <detail>` | Email/username/password/avatar validation |
| 401 | `INVALID_CREDENTIALS` | `invalid credentials` | Wrong credentials or empty fields |
| 401 | `UNAUTHORIZED` | `unauthorized` | Missing/invalid/expired JWT; unknown/expired/revoked/blank refresh |
| 404 | `NOT_FOUND` | `resource not found` | Unknown user |
| 409 | `CONFLICT` | `email or username already exists` | SQL uniqueness `23505`, including profile PATCH |
| 429 | `RATE_LIMITED` | `too many login attempts` | Failure threshold |
| 500 | `INTERNAL_ERROR` | `internal server error` | Unexpected DB/Redis/crypto error; details logged only |

Axum extractor errors for malformed JSON, invalid UUID or content type use default plain text, not this format.

## 6. Tokens and Security

### Access JWT
- Algorithm RS256 (`alg: RS256`).
- Claims `sub` (UUID), `username`, `iss`, `aud`, `iat`, `exp` (`iat + ACCESS_TOKEN_TTL_SECS`).
- `/users/me` and `/users/{id}` validate RS256 configured issuer/audience. ES256 fallback is inconsistent with issued signatures and ineffective; see [technical debt](../plans/ecarts-documentation-et-dette.md).
- Community/chat use RS256-only `shared_auth::JwtValidator`.

### Refresh Token
- Opaque 32 random bytes (`rand::rng().fill`), 64 hex characters.
- Unique hex SHA-256 in `refresh_tokens.token_hash`.
- Every refresh revokes old token and issues new one; logout revokes provided active hash.

### Login Rate Limiting
- Redis key `auth:login_attempts:{email}`, normalized email.
- Failure (unknown email or wrong password): INCR; count 1 sets `EXPIRE LOGIN_WINDOW_SECS`.
- GET before attempt; ≥ threshold returns 429. Success DEL.
- **Fail-open** on Redis connection/read/write error.
- Not applied to register, refresh, logout or users endpoints.
- Email-based limit, no IP protection; distributed attacks can target multiple emails. Source notes possible normalization inconsistencies.

### Passwords
- `Argon2::default()` (Argon2id, crate defaults).
- Byte lengths, so multibyte UTF-8 reaches limits sooner than character counts.

### CORS
- Only localhost:4200 and localhost:8080; no cookies or `allow_credentials`, Authorization header auth.

## 7. Observability, Lifecycle and Limitations

- JSON stdout via `tracing_subscriber`, `RUST_LOG` default `info,auth_service=debug`; DB/crypto errors logged with `tracing::error!`.
- No OpenTelemetry in auth; `shared_telemetry` unused.
- Static `/health` only, no readiness check.
- No graceful shutdown (`axum::serve(listener, app).await`).
- Automatic `sqlx::migrate!("./migrations")` at startup.
- No incoming gRPC (`AUTH_GRPC_ADDR` ignored).

## 8. Status Matrix

| Item | Status | Note |
|---|---|---|
| Registration/login/rotating refresh/logout | Implemented on `main` | See endpoints |
| GET/PATCH own profile, GET public profile | Implemented | |
| RS256 JWT, Argon2id, SHA-256 refresh hash | Implemented | |
| Login rate limiting | Implemented | Fail-open, email only |
| `/health` | Implemented | Static |
| Refresh reuse detection | Not implemented | Revocation only |
| `/ready`, graceful shutdown | Designed, not delivered (`objectif`) | Added there |
| Configurable CORS | Designed, not delivered | Two fixed origins on `main` |
| PEM files (`*_FILE`, `JWT_PUBLIC_KEY_PATH`) | Designed, not delivered | PEM env only on `main` |
| OTLP | Not implemented | JSON logs only |
| gRPC | Technical debt | Env variable unused |
| ES256 fallback | Technical debt | Inconsistent dead code |

## 9. Verifiable Acceptance Criteria

1. Valid register → 201, Bearer token type and configured `expires_in`.
2. Duplicate email/username → 409 CONFLICT.
3. Password shorter than eight bytes → 400 BAD_REQUEST.
4. After five failed logins for normalized email, sixth → 429 even with correct password until window expires.
5. Valid refresh revokes old token and issues new pair; reuse → 401.
6. Logout without JSON rejected; `{}` or valid refresh token → 204, provided token revoked.
7. GET own profile without Bearer → 401 UNAUTHORIZED.
8. GET public profile returns only id, username, avatar_key, no email.
