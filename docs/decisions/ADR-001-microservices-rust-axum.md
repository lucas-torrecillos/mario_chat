# ADR-001 — Rust/Axum microservices and shared Cargo workspace

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

Mario Chat must provide real-time messaging with accounts, communities, channels, messages and presence. The `main` repository contains three distinct backend services (`auth_service`, `community_service`, `chat_service`) and an Angular frontend. The technology choice had to support static compilation, predictable WebSocket performance and shared contracts between services.

## Decision

- Write the three services in **Rust** (2024 edition), using **Axum** for HTTP, **SQLx** for PostgreSQL, **tonic** for gRPC and **tracing** for logs.
- Group these services in a **single Cargo workspace** (`back/Cargo.toml`) with three business crates (`auth_service`, `community_service`, `chat_service`) and three shared crates:
  - `shared/contracts`: real-time event structures (`RealtimeEvent`, `PresenceUpdate`, etc.) and generated proto module (`feature = "grpc"`), built using `tonic-build`;
  - `shared/auth`: RS256 `JwtValidator` and `AccessTokenClaims`;
  - `shared/telemetry`: OpenTelemetry OTLP initialization and `tracing` logs.
- Build one Docker image per service using a `rust:1.94-bookworm` builder and a `debian:bookworm-slim` runtime image (the Dockerfiles copy all of `back/` to satisfy workspace requirements).

## Alternatives Considered

- **Axum monolith**: simpler deployment and testing, but inconsistent with the educational microservices objective and database ownership boundaries.
- **Node.js/NestJS**: more familiar ecosystem for frontend developers, but weaker typing of shared contracts and less opportunity to explore Rust real-time programming.
- **Go**: a good WebSocket compromise, but without the crate sharing and generic typing already selected by the team.
- **Multi-repository workspace**: better version isolation but more complicated contract changes and CI; the monorepo was preferred for a school project.

## Consequences

### Positive

- Shared event contracts and JWT validation are consistent at compile time as long as all services use the same workspace version.
- Strong typing of DTOs, errors and SQL queries.
- Self-contained images without a heavy service runtime.

### Negative / Risks

- Changes to `shared/contracts` affect all three services and the frontend, which manually duplicates TypeScript types.
- Dockerfiles rebuild the entire workspace for each service (build time and context size); `objectif` adds `.dockerignore` files and more targeted Dockerfiles not present on `main`.
- No CI exists on `main`; tests are limited to six Rust unit tests (four for `resolve_invite_code`, two for `constant_time_eq`).
- `shared/telemetry` is not used by `auth_service` on `main`, resulting in asymmetric observability.
