# ADR-003 — RS256 JWTs and rotating opaque refresh tokens

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

All three services must authenticate requests without synchronously calling `auth_service`. The frontend is a SPA; sessions must expire, be revocable at logout and be renewable without requiring the password for every request.

## Decision

- **Passwords**: hash using `Argon2::default()` (Argon2id, random salt, PHC format) and verify through `argon2`.
- **Access token**: JWT signed with **RS256** by `auth_service` using `JWT_PRIVATE_KEY_PEM`, verified in all three services by `shared_auth::JwtValidator` with `JWT_PUBLIC_KEY_PEM`.
  - Claims: `sub` (UUID), `username`, `iss`, `aud`, `iat`, `exp`.
  - Lifetime: `ACCESS_TOKEN_TTL_SECS` (default 900 s).
  - Validation: RS256 algorithm, signature, `exp`, `iss`, `aud`, and required `sub`/`exp`/`iss`/`aud` claims.
- **Refresh token**: random opaque 32-byte value encoded in hexadecimal, stored only as a **hexadecimal SHA-256 hash** in `refresh_tokens.token_hash`, alongside `user_id`, `expires_at`, `revoked_at`, `created_at`.
  - Lifetime: `REFRESH_TOKEN_TTL_DAYS` (default seven days).
  - **Rotation**: `POST /auth/refresh` verifies a non-revoked, non-expired token, sets the old token's `revoked_at = NOW()`, then inserts and returns a new pair.
  - **Transport**: the refresh token is returned in the JSON body with the access token; the frontend stores both in `localStorage` (`mario_access_token`, `mario_refresh_token`). No cookie is used on `main`.
- **Logout**: `POST /auth/logout` revokes the supplied refresh token (JSON body required, e.g. `{}` or `{"refresh_token":"..."}`).
- **Login rate limiting**: Redis counter `auth:login_attempts:{email}`, threshold `LOGIN_MAX_ATTEMPTS` (default 5), window `LOGIN_WINDOW_SECS` (default 300 s), fail-open on Redis errors.

## Alternatives Considered

- **Opaque Redis sessions**: simple, immediate revocation, but each request requires a Redis lookup or load by services and does not demonstrate stateless RS256 validation.
- **Symmetric HS256 JWTs**: simpler but require sharing the signing secret with every service.
- **Opaque access tokens**: same centralized storage drawback.
- **Refresh token in an `HttpOnly` cookie**: more resistant to XSS, but needs finer CORS/credentials configuration; the `auth_service` README incorrectly claims this, while `main` does not implement it.

## Consequences

### Positive

- Services verify access tokens locally, without depending on `auth_service` for every request.
- A leaked database does not directly reveal usable refresh tokens (only SHA-256 hashes).
- Rotation occurs at every refresh.

### Negative / Risks

- **`localStorage`**: accessible to page JavaScript and thus vulnerable to XSS.
- **Non-atomic rotation**: `find_valid_refresh_token` and `revoke_refresh_token_by_id` are not in a locked transaction; two concurrent refreshes can both succeed. No reuse detection or token-family revocation exists.
- **Incomplete revocation**: an access token remains valid until `exp` after logout or account deletion.
- **Dead ES256 code**: `auth_service` attempts an inconsistent `from_ec_pem`/`ES256` fallback despite the mandatory `RS256` header; remove it.
- **Logout requires JSON**: a bodyless request fails in the Axum extractor.
- **Limited rate limiting**: login only, per email, no register/refresh limit and fail-open if Redis is unavailable.
