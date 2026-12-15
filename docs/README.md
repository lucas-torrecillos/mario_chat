# Mario Chat — Design Documentation

This directory documents the current submitted source snapshot and the intended evolution of Mario Chat. Existing architecture documents, ADRs, RFCs and component specifications are retained in their original language and structure. Some were written against an earlier `main` reference and discuss an alternative `objectif` branch. The current source code takes precedence; branch-only proposals and planned improvements must not be reported as implemented without verification.

## Architecture and specifications

| Document | Scope |
|---|---|
| [Architecture overview](architecture/vue-ensemble.md) | Components, deployment, routing and sequence diagrams |
| [Data model](architecture/modele-donnees.md) | PostgreSQL schemas, Redis and service ownership |
| [Security](architecture/securite.md) | Authentication, authorization and trust boundaries |
| [Real-time architecture](architecture/temps-reel.md) | WebSocket, gRPC and Redis Pub/Sub |
| [Auth specification](specifications/auth-service.md) | Accounts, sessions and profiles |
| [Community specification](specifications/community-service.md) | Communities, members, channels and permissions |
| [Chat specification](specifications/chat-service.md) | Messages, pagination and read states |
| [Frontend specification](specifications/frontend.md) | Angular components, services and interactions |
| [Infrastructure specification](specifications/infrastructure.md) | Compose topology, routing and configuration |
| [Shared contracts](specifications/contrats.md) | HTTP, gRPC and WebSocket contracts |

## Architecture Decision Records

- [ADR-001 — Rust microservices and shared workspace](decisions/ADR-001-microservices-rust-axum.md)
- [ADR-002 — PostgreSQL database isolation](decisions/ADR-002-isolation-postgresql-par-service.md)
- [ADR-003 — RS256 and rotating refresh tokens](decisions/ADR-003-jwt-rs256-et-refresh-rotatif.md)
- [ADR-004 — Traefik gateway](decisions/ADR-004-passerelle-traefik.md)
- [ADR-005 — Community/Chat separation and internal API](decisions/ADR-005-decoupage-community-chat-et-api-interne.md)
- [ADR-006 — WebSocket, Redis and gRPC](decisions/ADR-006-temps-reel-websocket-redis-grpc.md)
- [ADR-007 — Shared contracts and telemetry](decisions/ADR-007-contrats-partages-et-telemetrie.md)
- [ADR-008 — Angular standalone and signals](decisions/ADR-008-frontend-angular-standalone.md)
- [ADR-009 — Environment configuration and secrets](decisions/ADR-009-configuration-secrets-env.md)

## RFCs

- [RFC-001 — Authentication, sessions and profiles](rfc/RFC-001-authentification-sessions-profil.md)
- [RFC-002 — Communities, roles, channels and invitations](rfc/RFC-002-communautes-roles-salons-invitations.md)
- [RFC-003 — Messaging and read states](rfc/RFC-003-messagerie-read-states.md)
- [RFC-004 — Real-time transport](rfc/RFC-004-temps-reel.md)
- [RFC-005 — Event contracts and convergence](rfc/RFC-005-contrats-evenements-et-convergence.md)
- [RFC-006 — Operations and observability](rfc/RFC-006-exploitation-observabilite-configuration.md)

## Product, delivery and operations

| Document | Scope |
|---|---|
| [User stories](user-stories/user-stories.md) | Scope and verifiable acceptance criteria |
| [Implementation plan](plans/plan-implementation.md) | Release gate and prioritized development roadmap |
| [Designed but not delivered](plans/fonctionnalites-non-developpees.md) | Future capabilities and availability/scaling design |
| [Documentation gaps and technical debt](plans/ecarts-documentation-et-dette.md) | Known risks and remediation |
| [Local operations](ops/exploitation-locale.md) | Installation, diagnostics, updates and data retention |
| [Root README](../README.md) | Project introduction and local setup |

## Current status

The local MVP comprises Auth, Community and Chat Rust services, Angular, Traefik, PostgreSQL and Redis. Message persistence and read-state updates are implemented; live event delivery is best-effort. Public and private communities, public profile lookup and polling-based presence are present. The profile screen is currently read-only despite the backend update API. Automatic reconnection, UI history pagination, full mobile responsiveness, light theme support and production redundancy are not delivered in this snapshot. See the debt register and roadmap for the remaining work.

Status labels throughout the documentation distinguish implementation from partial implementation and design proposals. Source inspection is not equivalent to a passed runtime test. Acceptance criteria in the user stories are intended to be executed and recorded before release.
