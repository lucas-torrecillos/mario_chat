# RFC-001 — Authentication, sessions and profiles

- **Status**: Accepted (retrospective documentation of `main` and convergence proposals)
- **Date**: 2026-12-15
- **Scope**: `auth_service`, `shared/auth`, `front` (token storage, guard, interceptor)

## Summary

This RFC defines the identity service's expected behavior and gaps between `main` and its security objectives: registration, login, token issuance and rotation, logout, profiles and client-side access control.

## Implemented State on `main`

### Endpoints (`auth_service`)

| Method | Route | Auth | Response |
|---|---|---|---|
| `GET` | `/health` | No | `200 {"status":"ok","service":"auth_service"}` |
| `POST` | `/auth/register` | No | `201` + `AuthTokensResponse` (immediate session) |
| `POST` | `/auth/login` | No | `200 AuthResponse` |
| `POST` | `/auth/refresh` | No | `200 AuthResponse` |
| `POST` | `/auth/logout` | No | `204`, JSON body required (`{}` or `{"refresh_token":"..."}`) |
| `GET` | `/users/me` | Bearer | `200 PublicUser` |
| `PATCH` | `/users/me` | Bearer | `200 PublicUser` |
| `GET` | `/users/{user_id}` | Bearer | `200 PublicProfile {id, username, avatar_key}` |

See [auth-service specification](../specifications/auth-service.md) for DTOs and validation.

### Applied Design Decisions

- Passwords hashed with **Argon2id** (random salt, PHC format).
- **RS256 JWT** access token with `sub`, `username`, `iss`, `aud`, `iat`, `exp`; `ACCESS_TOKEN_TTL_SECS` defaults to 900 s, issuer `mario-chat-auth`, audience `mario-chat-services`.
- Opaque 32-byte hexadecimal refresh token, stored as **SHA-256 hash** in `refresh_tokens.token_hash`, `REFRESH_TOKEN_TTL_DAYS` defaults to seven days, rotation on each refresh.
- Redis login rate limiting: `auth:login_attempts:{email}`, five attempts per 300 s, fail-open on Redis errors.
- Centralized `JwtValidator` in `shared/auth`.
- Frontend tokens in `localStorage`, interceptor refreshes on 401 (single queue), guard on `/chat` and `/profile`.

### Validation

| Field | Rule |
|---|---|
| `email` | Trim, lowercase, contains `@` and `.`, at most 255 bytes, unique |
| `username` | Trim, 3..50 bytes, unique; no character restrictions or Unicode normalization |
| `password` | 8..128 bytes |
| `avatar_key` | Trim; defaults to `mario_default` at registration; not validated against frontend `AVATAR_OPTIONS` (only length 1..100 on PATCH) |
| `PATCH /users/me` | All fields optional; no fields returns unchanged user; username revalidated 3..50, avatar key trimmed 1..100 |

## Gaps and Limitations

1. **Incorrect `back/auth_service/README.md`**: claims cookies, `avatar_url`, `custom_status`, `SERVER_PORT`, RSA private keys read from files and a non-rotating or plaintext refresh token. `main` uses JSON bodies, `avatar_key`, `AUTH_HTTP_ADDR`, `JWT_PRIVATE_KEY_PEM` and rotation.
2. **Non-atomic refresh**: `find_valid_refresh_token` and `revoke_refresh_token_by_id` lack a transaction/lock; concurrent requests can both renew the same token. No reuse detection or family revocation.
3. **Fragile logout**: `/auth/logout` requires a decodable JSON body and content type. Missing token revokes nothing but still returns `204`.
4. **No register/refresh rate limiting**; email-based login keys may enable account lockout or case-based bypass where normalization is inconsistent.
5. **No access token revocation**: access tokens remain valid until `exp` after logout.
6. **Dead ES256 code**: generation fallback `from_ec_pem`/`ES256` conflicts with RS256 validation and is unreachable.
7. **Community JWT validator**: actual HTTP/WS validator built by `ws::session::load_jwt_validator` defaults to `auth_service` / `mario_chat` and falls back to `JWT_PUBLIC_KEY_PATH`, unlike `Config` defaults `mario-chat-auth` / `mario-chat-services`. See [real-time architecture](../architecture/temps-reel.md).
8. **Configuration**: `AUTH_HTTP_ADDR` defaults to `0.0.0.0:8080` but Compose sets `8081`; `AUTH_GRPC_ADDR` exists without a running gRPC server; `.env.example` contains `JWT_AUDIENCE=mario-chat` and empty `INTERNAL_SERVICE_TOKEN=`.
9. **No telemetry**: `auth_service` does not initialize `shared/telemetry`, gracefully shut down or expose `/ready`.
10. **Read-only profile on `main`**: frontend displays account information but does not expose an edit form despite `PATCH /users/me`.
11. **Frontend**: no proactive renewal, only on 401; refresh failure clears session without notice; no multi-tab management.
12. **Partial validation**: lengths counted in bytes (`len()`); usernames allow spaces, emoji and control characters without Unicode/case normalization; registration avatar not checked against `AVATAR_OPTIONS` (frontend fallback only when displaying).

## Convergence Proposal

1. Rotate within a SQL transaction: `SELECT ... FOR UPDATE`, verify `revoked_at IS NULL AND expires_at > NOW()`, revoke and insert replacement. Add `replaced_by` / `family_id`; reuse of a revoked token revokes its whole family.
2. Make logout body optional (`Option<Json<LogoutRequest>>`), revoke supplied session/family tokens or return explicit `400`; frontend always sends refresh token.
3. Rate-limit registration by IP and refresh by token/IP; normalize email before Redis keys and support configurable fail-closed behavior.
4. Remove ES256 fallback, align `AUTH_HTTP_ADDR` (8081 everywhere), remove unused `AUTH_GRPC_ADDR`, initialize telemetry, add DB+Redis `/ready` and graceful shutdown.
5. Restrict usernames (e.g. `^[a-zA-Z0-9_-]{3,50}$`), validate avatar against a shared list, count user-facing lengths in characters while keeping a byte bound for Argon2.
6. Add profile edit form, proactive refresh based on `exp` and user-facing errors.
7. Rewrite `back/auth_service/README.md` or link to this documentation.

## Alternatives Considered

- `HttpOnly` cookie refresh token + CSRF token: reduces XSS exposure, requires credentialed CORS, SameSite and dedicated frontend handling.
- Opaque sessions: immediate revocation at per-request cost, losing stateless RS256 validation.
- External identity provider (Keycloak, Ory): comprehensive but oversized for the educational objective.

## Open Questions

- Maintain compatibility with previously issued tokens during hardening?
- What email verification level is required (none on `main`)?
- Should users delete accounts, and how should chat/community retention or anonymization work without cross-database FKs?
