# RFC-003 — Messaging, history and read states

- **Status**: Accepted (retrospective documentation of `main` and convergence proposals)
- **Date**: 2026-12-15
- **Scope**: `chat_service`, internal permission calls, `front` (chat component)

## Summary

`chat_service` stores messages and read states in `messaging_db` and relies on `community_service` for all permission decisions. This RFC documents `main`, API limitations and a hardening/extension plan.

## Implemented State on `main`

### Endpoints

| Method | Route | Permission | Response |
|---|---|---|---|
| `GET` | `/health` | None (DB check) | `200` / text error |
| `GET` | `/channels/{id}/messages` | `can_read` | `200` message list (limit 1..100, default 50, UUID `before`) |
| `POST` | `/channels/{id}/messages` | `can_post` | `201` created message; best-effort gRPC `MessageCreate` |
| `DELETE` | `/channels/{id}/messages/{message_id}` | Author or `can_moderate_messages` | `204`; soft deletion; best-effort `MessageDelete` |
| `GET` | `/channels/{id}/read-state` | `can_read` | `200` state or `null` |
| `PUT` | `/channels/{id}/read-state` | `can_read` | `200` state (monotonic upsert) |
| `GET` | `/channels/{id}/unread-count` | `can_read` | `200` count |

### Business Rules

- Content trimmed, nonempty, maximum 2000 characters; trimmed text stored.
- Only author or user with `can_moderate_messages` deletes; `deleted_at` soft-deleted messages are excluded from history/counts.
- Read state PUT validates an active message of the requested channel; monotonic (older/equal position returns unchanged state).
- Unread count is active channel messages after the user's `last_read_message_id`, or all active messages if no state.
- History sorted newest first, filtered by `created_at`/`id` before cursor.
- Every operation calls `GET {COMMUNITY_SERVICE_URL}/internal/channels/{channel_id}/permissions/{user_id}` with `x-internal-token`, 2 s / 5 s timeouts. 404 → `404 Channel not found`; wrong channel/user response → `502`; unavailable connection → `503 Community Service unavailable`.
- Errors are plain text (e.g. `401 Invalid or expired token`, `403 Forbidden`), not uniform JSON.
- POST/DELETE publish to community via gRPC (`PublishEvent`, `Target::ChannelId`); failures logged as warnings without failing HTTP request.

### Configuration

`DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE`, `COMMUNITY_SERVICE_URL`, `REALTIME_SERVICE_URL`, `INTERNAL_SERVICE_TOKEN`, `HOST`/`PORT` (8083 default), `OTEL_EXPORTER_OTLP_ENDPOINT`, `RUST_LOG`. No incoming gRPC server or graceful shutdown on `main` (shutdown added in `objectif`).

## Gaps and Limitations

1. Strong synchronous coupling: all operations, including reads, depend on community availability and latency.
2. Unstructured plain-text errors and nonuniform codes are difficult for frontend consumption.
3. Best-effort events: gRPC/Redis failure leaves a persisted message without live broadcast; no outbox/retry, client must reload history.
4. `MessageDelete` payload on `main` (`{message_id, channel_id}`) lacks `author_id`/`deleted_by` expected by `objectif`; see RFC-005.
5. Read-state monotonicity relies on message order; the original review notes no explicit transaction/lock preventing concurrent PUT overwrite.
6. Unread count may be costly, count per request without a separately documented dedicated index (see [data model](../architecture/modele-donnees.md)).
7. History has no structured pagination envelope; clients derive cursor from first/last item. Frontend loads latest 50 without load-more.
8. Reactions, edits, attachments, threads and mentions outside `main` and not designed in `objectif` either.
9. Minimal validation: no user rate limit for spam, content filtering or byte-length bound.
10. Messages only carry `author_id`; names/avatars require non-batched `/users/{id}` calls, no server enrichment.
11. No chat-service tests on `main`.
12. `GET /read-state` returns literal JSON `null` when absent; client handles explicitly.

## Convergence Proposal

1. Short local permission cache or Redis cache invalidated by events; circuit breaker on community; uniform JSON errors (`ProblemDetails` or equivalent).
2. Outbox in `messaging_db` plus asynchronous relay with retry/DLQ, or at minimum failure logging and metrics.
3. Adopt enriched `MessageCreated {message_id, channel_id, author_id, content, created_at}` and `MessageDeleted {message_id, channel_id, author_id, deleted_by}` from `objectif` with coordinated frontend migration (RFC-005).
4. Atomic read-state conditional SQL upsert or transaction; check channel membership of message in same query.
5. History `{items, next_cursor}`, PATCH message edit, Redis user-based creation rate limit, byte-size bounds.
6. Add `/ready`, graceful shutdown, propagate traces via gRPC `trace_parent` and internal HTTP headers.
7. Integration tests for permissions, author/moderator deletion, monotonic read state and unread counts.

## Alternatives Considered

- Full history on client: simple, not scalable and does not solve read states.
- Redis unread counters: faster, but creates two sources of truth and loss on restart without persistence.
- NoSQL messages: appropriate at scale but loses existing SQLx and transaction benefits.

## Open Questions

- Retain soft-deleted messages for audit/moderation or purge after a delay?
- Should only authors edit messages, with what edit history?
- How to enrich usernames/avatars server-side without strong `auth_service` dependency?
