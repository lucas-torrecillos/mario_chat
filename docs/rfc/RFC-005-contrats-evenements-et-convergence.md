# RFC-005 — Event contracts and `main` / `objectif` convergence

- **Status**: Accepted (retrospective documentation of `main` and convergence proposals)
- **Date**: 2026-12-15
- **Scope**: `shared/contracts`, `proto/realtime.proto`, `chat_service`, `community_service`, `front` (`models/chat.model.ts`, `RealtimeService`, `ChatComponent`/`WorkspaceComponent`)

## Summary

The unmerged `objectif` branch (commit `2d9de3b`) proposes new real-time event contracts and HTTP DTOs. Changes are **incompatible** with serialized `main` contracts due to different variant names and fields. This RFC compares contracts and defines convergence without breaking existing clients.

## Real-time Contract Comparison

### `shared/contracts` — `RealtimeEvent`

| Aspect | `main` | `objectif` |
|---|---|---|
| Variant names (`type` tag) | `PresenceUpdate`, `TypingStart`, `MessageCreate`, `MessageDelete` (PascalCase) | `PRESENCE_UPDATE`, `TYPING_START`, `MESSAGE_CREATED`, `MESSAGE_DELETED` (`rename_all = "SCREAMING_SNAKE_CASE"`) |
| Envelope | `{"type":"MessageCreate","payload":{...}}` | `{"type":"MESSAGE_CREATED","payload":{...}}` |
| Message creation | `MessageCreated { id, channel_id, author_id, content, created_at }` | `MessageCreated { message_id, channel_id, author_id, content, created_at }` |
| Deletion | `MessageDeleted { message_id, channel_id }` | `MessageDeleted { message_id, channel_id, author_id, deleted_by }` |
| Typing | `TypingStart(TypingIndicator { channel_id, user_id, started_at })` | Same, SCREAMING_SNAKE_CASE variant |
| Presence | `PresenceUpdate(PresenceUpdate { user_id, status, updated_at })`, `PresenceStatus` in SCREAMING_SNAKE_CASE | Same |

`main` JSON `{"type":"MessageCreate","payload":{"id":...}}` is not recognized by `objectif` frontend, which expects `MESSAGE_CREATED` and `payload.message_id`. The reverse is also incompatible. Migrate Rust shared contracts and handwritten TypeScript types together.

### `proto/realtime.proto`

No change to gRPC messages between branches (`PublishEventRequest { event_type, target, payload_json, trace_parent }`, `GetPresences`, `DisconnectUser`). `event_type` is informational; `payload_json` is deserialized into `RealtimeEvent` and reserialized into `DISPATCH`. Rust contract changes therefore propagate to WS without proto changes.

## Other `main` → `objectif` Differences (Backend and Infrastructure)

| Area | `main` | `objectif` |
|---|---|---|
| Auth config | `JWT_PRIVATE_KEY_PEM` / `JWT_PUBLIC_KEY_PEM`, `AUTH_HTTP_ADDR` default `8080:8080` (as recorded in source RFC) | PEM files (`*_FILE`, `JWT_PUBLIC_KEY_PATH` via `shared_auth::load_pem`), default `0.0.0.0:8081`, `CORS_ALLOWED_ORIGINS` |
| Auth lifecycle | No `/ready`, no shutdown | `/ready` + graceful shutdown |
| Auth model | `UserProfile` | `PublicProfile`, same shape |
| Community config | `Config`: `HOST`, `PORT`, `DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE`; `REDIS_URL`, `GRPC_ADDR`, `INTERNAL_SERVICE_TOKEN`, `OTLP_ENDPOINT` read ad hoc; no CORS | Separate `INTERNAL_API_TOKEN`, `GRPC_INTERNAL_TOKEN`, CORS, file keys via `load_pem`, `GRPC_ADDR`/`REDIS_URL` in config, default audience `mario-chat` |
| Invitations | Regenerate on public allowed; public→private no code; `/communities/me` and `/communities/mine` | Reject public regeneration (`Public communities do not use invite codes`); generate on public→private; only `/communities/mine` |
| Channels | `GET /communities/{id}/channels`, `PATCH /channels/{id}`, `DELETE /channels/{id}` | Adds `GET /channels/{id}` (member; `moderator_only` staff only) |
| Community DTO/validation | Omitted `invite_code` if `None`; `role` only private detail and `/communities/me`; icon key unvalidated | Icon key 1..64; invite code hidden from lists/non-staff; create returns no role |
| gRPC auth | `x-internal-token` only | Also accepts `Authorization: Bearer`; `internal_auth.rs` |
| Chat lifecycle | No `/ready` or graceful shutdown | Both added |
| Events | `MessageCreate`, `MessageDelete` | `MESSAGE_CREATED`, `MESSAGE_DELETED` with `message_id`/`author_id`/`deleted_by` |
| Frontend | `ChatComponent` at `/chat` | `WorkspaceComponent` at `/app` (465 TS + 229 HTML lines), `api-error.ts` + spec, `UserService` cache, `environment.production.ts`, default/wildcard `/app` |
| Tests claimed | Six Rust tests, one obsolete spec | README claims Rust/JWT/validation/invitation and frontend Vitest; **Vitest absent from diff** |

See [full inventory](../plans/fonctionnalites-non-developpees.md).

## Proposed Convergence Procedure

### Option A — Adopt `objectif` Contract (Recommended)

1. Port shared contract changes (`rename_all = "SCREAMING_SNAKE_CASE"`, `message_id`, `author_id`, `deleted_by`).
2. Simultaneously update chat constructors (`MessageCreated`, `MessageDeleted` with `deleted_by`), gRPC server (no serialization code change) and Angular `RealtimeService` and chat/workspace components.
3. If `main` clients exist, support both forms for one release (`type`, `message_id ?? id`) and normalize on receipt; temporary server contract option possible.
4. Add shared Rust JSON snapshot serialization and TypeScript tests.

### Option B — Keep `main` Contract and Adapt `objectif`

1. Keep variant names and `id`; add optional `author_id`/`deleted_by` (`Option<Uuid>`, `skip_serializing_if`).
2. Adapt workspace and realtime service in `objectif` to `MessageCreate`/`MessageDelete` and `payload.id`.

### Other Differences

- Secrets: generalize `shared_auth::load_pem`, `*_FILE`/`JWT_PUBLIC_KEY_PATH`; remove inconsistent defaults (`auth_service`/`mario_chat`, port 8080).
- Internal tokens: decide shared vs split (`INTERNAL_API_TOKEN`, `GRPC_INTERNAL_TOKEN`), document rotation, reject empty values.
- Business invariants: port public→private code generation and public regeneration rejection; add missing channel endpoint if workspace uses it.
- Operations: port `/ready`, graceful shutdown, CORS, restricted network and protected dashboard (RFC-006).
- Frontend: select `ChatComponent` (`/chat`) or `WorkspaceComponent` (`/app`); keep `/chat` redirect if changing URL; independently port `api-error.ts` and user cache.
- Tests: verify actual Vitest/test presence rather than trusting `objectif` README.

## Risks

- Uncoordinated migration silently drops real-time messages (unknown event type emitted by Subject, not displayed).
- Extensive divergence between branches; direct merge produces conflicts and Rust compilation inconsistencies.
- Remove temporary dual contract promptly to avoid technical debt.

## Open Questions

- Any external clients to support?
- Version the WebSocket protocol (`version` in `HELLO`) for future changes?
