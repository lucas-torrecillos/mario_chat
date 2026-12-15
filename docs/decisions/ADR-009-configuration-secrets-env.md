# ADR-009 — Environment-variable configuration and secrets

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

Services must run locally (Docker Compose) and outside Docker (cargo run/npm), with different parameters (database URLs, JWT keys, internal tokens, ports). The repository is public/shared: real secrets must not be versioned.

## Decision

- Configure each service **exclusively through environment variables**, read at startup in `Config::from_env()` / `AppConfig::from_env()`:
  - `DATABASE_URL`, `REDIS_URL`, `PORT`/`HOST` (or `AUTH_HTTP_ADDR`);
  - `JWT_PRIVATE_KEY_PEM`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE`;
  - `ACCESS_TOKEN_TTL_SECS`, `REFRESH_TOKEN_TTL_DAYS`, `LOGIN_MAX_ATTEMPTS`, `LOGIN_WINDOW_SECS`;
  - `INTERNAL_SERVICE_TOKEN` (HTTP and gRPC in `community_service`, HTTP+gRPC in `chat_service`);
  - `COMMUNITY_SERVICE_URL`, `REALTIME_SERVICE_URL`, `GRPC_ADDR`, `RUST_LOG`, OTLP endpoints.
- Provide a documented `.env.example` and an unversioned local `.env` (`.gitignore`).
- Use Docker Compose interpolation with defaults for non-secret parameters and `${VAR:?message}` for required secrets (`INTERNAL_SERVICE_TOKEN`), plus `${JWT_PRIVATE_KEY_PEM}` / `${JWT_PUBLIC_KEY_PEM}` without defaults.
- Do not mount business configuration files or a secret vault; PEM keys are passed as environment variables on `main`.

## Alternatives Considered

- **Per-service TOML/YAML files**: readable but less suited to containers and environment-specific overrides.
- **Vault/Secrets Manager**: secure for production but adds a significant component and startup complexity for a local project.
- **Docker secrets / mounted files**: `objectif` approaches this with `JWT_*_PEM_FILE` and `scripts/generate-keys.mjs` writing `infrastructure/keys/`, but it is not implemented on `main`.
- **Hardcoded values**: rejected for security and portability reasons.

## Consequences

### Positive

- Simple twelve-factor deployment; the same binary runs locally and in containers.
- Secrets are absent from source code; Compose explicitly fails if `INTERNAL_SERVICE_TOKEN` is missing.
- Most variables are explicit and easily overridden in tests.

### Negative / Risks

- **`.env.example` inconsistent with `main`**: empty `INTERNAL_SERVICE_TOKEN=`, `JWT_AUDIENCE=mario-chat` while Compose/service defaults are `mario-chat-services`, and nonfunctional PEM placeholders.
- **Multiline PEM keys**: `main` expects PEMs in environment variables, awkward in `.env`; `objectif` adds `JWT_*_PEM_FILE` and a `load_pem` loader supporting escaped `\n`.
- **Inconsistent validation**: some invalid numbers silently fall back to defaults (`access_token_ttl_secs`), other missing required variables fail startup.
- **Plaintext secrets** in container environments and local `.env`; accidental commits or exposure via `docker inspect` are risks.
- **Different default ports and values**: `AUTH_HTTP_ADDR` defaults to `0.0.0.0:8080` in `Config` but Compose forces `8081`; `JWT_ISSUER`/`JWT_AUDIENCE` defaults differ between `Config` and `load_jwt_validator` in `community_service`.
- Observability also depends on non-harmonized variables (`OTLP_ENDPOINT` versus `OTEL_EXPORTER_OTLP_ENDPOINT`).
