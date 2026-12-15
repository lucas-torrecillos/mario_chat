# ADR-002 — Per-service PostgreSQL isolation on a single instance

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

The three services own different kinds of data: identity/sessions (`auth_service`), communities/channels/memberships (`community_service`), and messages/read states (`chat_service`). Local startup must remain simple while following the principle that each service owns its data.

## Decision

- Start **one PostgreSQL 16 instance** in Compose, with three logical databases and roles:
  - `identity_db` / `auth_service`;
  - `community_db` / `community_service`;
  - `messaging_db` / `chat_service`.
- Create roles and databases through `infrastructure/postgres/init/01-create-databases.sh`, executed on first volume initialization. The script enables `pgcrypto` and revokes `public` access to each database.
- Let each service run its own SQLx migrations at startup (`sqlx::migrate!`).
- **Disallow cross-database foreign keys**: `messages.author_id`, `community_members.user_id`, `communities.owner_id`, `messages.channel_id`, etc. are UUIDs without FKs. Services ensure integrity (JWT for identity, internal `chat_service → community_service` calls for membership and permissions).
- Do not share a schema or SQL client across services; each binary receives only its own database URL through `DATABASE_URL`.

## Alternatives Considered

- **One PostgreSQL instance per service**: maximum physical isolation, but heavier local setup (three containers and volumes), unnecessary for a single-machine project.
- **Single database and schema**: simpler joins and referential integrity, but strong coupling and loss of service autonomy.
- **Cross-database foreign keys through FDW**: disproportionate operational complexity and synchronous network dependencies between services.
- **NoSQL databases**: suitable for chat but less appropriate for membership/role relations, and already rejected by the team.

## Consequences

### Positive

- Clear ownership boundaries: services never read one another's tables.
- One PostgreSQL container and initialization script for local startup.
- Migrations are local to and versioned with each service.

### Negative / Risks

- **No cross-service referential integrity**: deleting an auth user leaves orphaned `owner_id`/`author_id` values; a logically deleted channel may still have stored messages.
- **Application coupling**: `chat_service` calls `community_service` on every request to verify permissions, adding an availability dependency.
- **Fragile initialization script**: role names, database names and passwords are interpolated directly into shell SQL; `.env` password changes after volume creation are not propagated.
- On `main`, PostgreSQL (`5432`) and Redis (`6379`) are published on all host interfaces; `objectif` restricts them to `127.0.0.1`.
- No integration tests on `main` verify consistency constraints (invalid UUIDs, nonexistent users).
