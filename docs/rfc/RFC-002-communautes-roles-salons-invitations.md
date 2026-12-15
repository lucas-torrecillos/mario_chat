# RFC-002 — Communities, roles, channels and invitations

- **Status**: Accepted (retrospective documentation of `main` and convergence proposals)
- **Date**: 2026-12-15
- **Scope**: `community_service` (HTTP, permissions, invitations, presence), frontend workspace

## Summary

`community_service` owns communities, memberships, roles, channels and invitations. This RFC describes the model and rules on `main` and proposes fixes for directory, invitation-code and internal-permission inconsistencies.

## Model and Rules on `main`

### Entities

- **Community**: `name` (2..100 after trim), `description` (≤ 1000), `icon_key` (default `mushroom`; database bounds 1..64, not validated on write on `main`; `objectif` adds `validate_icon_key`), `is_public`, optional `invite_code`, `owner_id`, timestamps, soft deletion (`deleted_at`).
- **Membership** (`community_members`): `(community_id, user_id, role)` with `role ∈ {owner, moderator, member}`, hard deletion when leaving.
- **Channel** (`channels`): `name` (1..64, lowercase/digits/hyphens), `channel_type ∈ {discussion, announcement}` (default `discussion`), `visibility ∈ {standard, moderator_only}` (default `standard`), `position` (default 0), soft deletion.
- **Creation**: transactional creation of community, owner membership and `general` channel (`discussion`, `standard`, position 0).

### Roles and Permissions

| Action | Owner | Moderator | Member | Non-member |
|---|---|---|---|---|
| View public community | Yes | Yes | Yes | Yes if authenticated, see limitations |
| View private community | Yes | Yes | Yes | No, except invitation-based detail |
| Join public community | — | — | — | Yes |
| Join private by code | — | — | — | Yes with valid code |
| Update/delete community | Yes | No | No | No |
| Generate/regenerate invitation | Yes | Yes | No | No |
| Change role (moderator/member) | Yes | No | No | No |
| Kick member | Yes (mod/member) | Yes (member only) | No | No |
| Create/update/delete channel | Yes | Yes | No | No |
| Read `standard` channel | Yes | Yes | Yes | No |
| Read `moderator_only` channel | Yes | Yes | No | No |
| Post in `discussion` | Yes | Yes | Yes if subscribed | No |
| Post in `announcement` | Yes | Yes | No | No |
| Moderate messages | Yes | Yes | No | No |

See [security architecture](../architecture/securite.md) and [community-service specification](../specifications/community-service.md).

### Invitations

- Private communities receive a random `invite_code` at creation; public communities do not.
- `POST /invites/{code}/join` adds a `member`, idempotent if already joined.
- Detail GET for a private community exposes `invite_code` to owner/moderator; lists omit it (`skip_serializing_if`).
- `POST /communities/{id}/invite/regenerate` generates a new code for owner **or moderator**; ordinary members receive `403`.

### Error Responses

**ProblemDetails** `{type, title, status, detail}` with prefix `https://mario-chat.local/errors/`; see [specification](../specifications/community-service.md).

### Internal API

- `GET /internal/channels/{channel_id}/permissions/{user_id}` protected by `x-internal-token` (constant-time comparison, token read per request).
- `GET /internal/communities/{community_id}/members/{user_id}`.

## Gaps and Limitations

1. Public directory requires JWT (`AuthUser`), so unauthenticated users cannot browse public communities. Frontend displays directory after login.
2. Frontend merges `/communities/me` and `/communities` using `canJoin` and 403 handling; duplicates/role inconsistencies are possible. `objectif` uses `/communities/mine` (alias on `main`) and dedicated `WorkspaceComponent`.
3. `invite_code` is omitted when `None`, but TypeScript declares `string | null`; tolerate missing values.
4. Public→private PATCH does **not** create an invitation code; manual regeneration is required.
5. Regeneration is allowed for public communities; `objectif` rejects it (`Public communities do not use invite codes`).
6. Codes are exposed only in detail responses, not lists; frontend must retrieve detail to show the code.
7. `/communities/me` and `/communities/mine` aliases retained; `role` populated in user lists.
8. Pagination default unclear: `RFC3339|uuid` cursor, limit 1..50 (default 20) on relevant lists; frontend uses no explicit parameter.
9. Soft-deleting communities/channels does not cascade across services; messages remain in `messaging_db` but become inaccessible through permissions.
10. `community_service:8082` is published on host; `/internal/*` is directly reachable, protected only by internal token.
11. `OTLP_ENDPOINT` differs from chat; no community CORS on `main` (`CORS_ALLOWED_ORIGINS` added on `objectif`); `Config` reads only `HOST`, `PORT`, `DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE`, other variables ad hoc in `main.rs`/middleware; limited graceful shutdown (SIGINT/SIGTERM).
12. `icon_key` not trimmed/bounded in create/update service; >64 characters produces SQL `500`, empty values accepted if column allows; `objectif` validates 1..64.
13. Four `resolve_invite_code` unit tests only; no HTTP/SQL integration tests.

## Convergence Proposal

1. Decide directory policy: make `GET /communities` publicly readable for public communities or explicitly require authentication and align frontend/documentation.
2. Generate an invite code transactionally on public→private, reject regeneration on public communities, expose codes only in owner/moderator detail.
3. Use `/communities/mine` for joined communities and `/communities` for directory without merging roles; handle omitted `invite_code`.
4. Add short permission cache or versioned contract; align HTTP/gRPC token loading and hot rotation; restrict internal ports to `127.0.0.1` (already in `objectif`).
5. Rename `OTLP_ENDPOINT` to `OTEL_EXPORTER_OTLP_ENDPOINT`; unify `/health` errors as JSON; add SIGINT shutdown.
6. Integration tests for create/delete transactions, public/private transitions, role authorization and channel name validation.

## Alternatives Considered

- Roles in JWT: removes internal API but delays role changes and reveals memberships.
- Replicated roles in `messaging_db`: decouples services but requires event-based synchronization.
- Named invitations (`invitations` table): traceability/expiry at higher complexity than a shared code.

## Open Questions

- Should invitation codes expire or be single-use (not on `main`)?
- May a moderator kick another moderator? `main` protects owners; confirm exact moderator rule with tests.
- What happens to messages in soft-deleted communities (purge or anonymization)?
