# Specification — `chat_service`

- **Overall status**: Implemented (`main`) for messaging, history and read states; operational and contract limitations remain.
- **Sources**: `back/chat_service/src/*`, `back/chat_service/migrations/*`.
- **Related documents**: [RFC-003](../rfc/RFC-003-messagerie-read-states.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [ADR-005](../decisions/ADR-005-decoupage-community-chat-et-api-interne.md), [data model](../architecture/modele-donnees.md), [real time](../architecture/temps-reel.md).

## 1. Role and Scope

`chat_service` handles channel messages, paginated history, soft deletion, per-user/channel read states and unread counts. It owns `messaging_db`.

It owns neither users nor channels: every request validates JWT via `shared_auth` and queries `community_service` through internal HTTP for permissions. After creation/deletion, it publishes best-effort real-time events using community's gRPC client.

## 2. Configuration

| Variable | Required | Default | Usage |
|---|---|---|---|
| `HOST` | No | `0.0.0.0` | HTTP bind address |
| `PORT` | No | `8083` | HTTP port |
| `DATABASE_URL` | Yes | — | PostgreSQL `messaging_db` |
| `JWT_PUBLIC_KEY_PEM` | Yes | — | Access-token verification |
| `JWT_ISSUER` | No | `mario-chat-auth` | Expected issuer |
| `JWT_AUDIENCE` | No | `mario-chat-services` | Expected audience |
| `COMMUNITY_SERVICE_URL` | No | `http://127.0.0.1:8082` | Internal community API |
| `REALTIME_SERVICE_URL` | No | `http://127.0.0.1:50051` | Community gRPC endpoint |
| `INTERNAL_SERVICE_TOKEN` | Yes | — (blank/whitespace error) | `x-internal-token` HTTP/gRPC |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | No | Disabled (empty/absent) | Nonempty enables `shared_telemetry`; else tracing logs |
| `RUST_LOG` | No | `info` | Local log filter |

Naming inconsistency: chat reads `OTEL_EXPORTER_OTLP_ENDPOINT`, community `OTLP_ENDPOINT`; neither is propagated in `main` Compose.

Outbound clients:
- Reqwest HTTP: connection timeout 2 s, request timeout 5 s, redirects disabled.
- Tonic gRPC: `connect_lazy`, connection timeout 2 s, request timeout 5 s.

## 3. Data Model (`messaging_db`)

### `messages` Table

| Column | Type / constraint | Note |
|---|---|---|
| `id` | `UUID PRIMARY KEY` | Service-generated (`Uuid::new_v4()`) |
| `channel_id` | `UUID NOT NULL` | No FK; channel in `community_db` |
| `author_id` | `UUID NOT NULL` | No FK; user in `identity_db` |
| `content` | `TEXT NOT NULL` | Stored unchanged, not trimmed after validation |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | Explicit `Utc::now()` supplied |
| `deleted_at` | `TIMESTAMPTZ NULL` | Soft deletion |

Index: `idx_messages_channel_created ON messages (channel_id, created_at DESC, id DESC)`.

### `read_states` Table

| Column | Type / constraint |
|---|---|
| `user_id` | `UUID NOT NULL` |
| `channel_id` | `UUID NOT NULL` |
| `last_read_message_id` | `UUID NOT NULL REFERENCES messages(id)` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

Composite primary key `(user_id, channel_id)`.

## 4. Authentication and Error Format

### `AuthenticatedUser`
- `Authorization: Bearer <token>` required on every `/channels/*` route.
- Plain-text 401: missing/unreadable header `"Missing or invalid Authorization header"`; wrong scheme `"Invalid authorization scheme"`; invalid/expired JWT `"Invalid or expired access token"`.
- Claim `sub` supplies user UUID.

### Error Format

All chat handler/extractor errors are plain-text `(StatusCode, String)` or `(StatusCode, &'static str)`. No structured JSON or ProblemDetails, unlike auth `{error,message}` and community ProblemDetails.

## 5. Community Permission Checks

`community::check_permissions(state, channel_id, user_id)` called before every operation.

`GET {COMMUNITY_SERVICE_URL}/internal/channels/{channel_id}/permissions/{user_id}` with `x-internal-token: INTERNAL_SERVICE_TOKEN`.

| Situation | Chat response |
|---|---|
| Network/connection error | `503 "Community Service unavailable"` |
| HTTP 404 | `404 "Channel not found"` |
| Other non-200/404 (including internal token 401) | `502 "Community Service request failed"` |
| Invalid JSON or mismatched channel/user | `502 "Invalid Community Service response"` |
| 200 but `can_read == false` for reads | `403 "You cannot access this channel"` |
| 200 but `can_post == false` for create | `403 "You cannot post messages in this channel"` |

DELETE checks read permission then moderation in SQL. History, GET/PUT read state and unread count require read permission. No cache; synchronous HTTP round trip per request, community outage leads to 503.

## 6. HTTP Endpoints

Public Traefik prefix `/api/channels/{channel_id}/...` (dedicated regex; see [infrastructure](infrastructure.md)); direct `/channels/{channel_id}/...`.

### 6.1 `GET /health`

- No auth; PostgreSQL `SELECT 1`.
- `200 "Chat Service is running"`, `503 "Database unavailable"`.
- Partial: combines liveness/readiness; separate `/ready` only in `objectif`.

### 6.2 `POST /channels/{channel_id}/messages`

- JWT + `can_post`.
- JSON `{"content":"Hello Mario"}`.
- `create_message` rejects `content.trim().is_empty()` with `400 "Message cannot be empty"`; `content.chars().count() > 2000` with `400 "Message is too long"` (Unicode characters).
- Stores content unchanged, including leading/trailing whitespace; ID and timestamp generated by service.
- After insert, constructs `RealtimeEvent::MessageCreate(MessageCreated { id, channel_id, author_id, content, created_at })`, calls gRPC `realtime::publish_event`, `event_type = "MESSAGE_CREATE"`, target ChannelId, empty trace parent, internal-token metadata.
- Best effort: serialization/RPC/`delivered=false` (`"Event delivery failed"`) warnings do not affect HTTP response.
- `201 Created` + `Message`:

```json
{
  "id": "<uuid>",
  "channel_id": "<uuid>",
  "author_id": "<uuid>",
  "content": "Hello Mario",
  "created_at": "2026-12-15T10:00:00Z",
  "deleted_at": null
}
```

- Errors 400 content, 401 JWT, 403 permission, 404 channel, 502/503 community error, 500 `"Failed to create message"` SQL.

### 6.3 `GET /channels/{channel_id}/messages`

- JWT + `can_read`.
- `limit` optional default 50, inclusive 1..100; otherwise `400 "Invalid history limit"` (not clamped). `before` optional cursor UUID.
- SQL filters `channel_id = $1 AND deleted_at IS NULL`; with cursor compares `(created_at, id)` to the tuple of `before` in same channel. Unknown/other-channel cursor yields NULL subquery and empty result.
- Order `created_at DESC, id DESC`, `LIMIT $2`.
- `200` JSON `Message[]`, no deleted messages or `next_cursor`; next page uses last item ID as `before`.
- Errors 400/401/403/404/502/503; `500 "Failed to retrieve messages"`.

### 6.4 `DELETE /channels/{channel_id}/messages/{message_id}`

- JWT + `can_read`.
- SQL `UPDATE messages SET deleted_at = NOW() WHERE id = $1 AND channel_id = $2 AND (author_id = $3 OR $4::BOOLEAN) AND deleted_at IS NULL`, `$4 = can_moderate_messages`.
- Row affected: publish best-effort `RealtimeEvent::MessageDelete(MessageDeleted { message_id, channel_id })`, `event_type = "MESSAGE_DELETE"`, then 204.
- No row: nonexistent, already deleted, wrong channel or unauthorized non-author → `404 "Message not found"` (intentionally indistinguishable).
- Errors 401/403 `"You cannot access this channel"`/404/502/503; 500 `"Failed to delete message"`.

### 6.5 `GET /channels/{channel_id}/read-state`

- JWT + `can_read`; read `(user_id, channel_id)`.
- `200 ReadState` or literal JSON `null` if absent:

```json
{
  "user_id": "<uuid>",
  "channel_id": "<uuid>",
  "last_read_message_id": "<uuid>",
  "updated_at": "2026-12-15T10:01:00Z"
}
```

- Errors 401/403/404/502/503; `500 "Failed to retrieve read state"`.

### 6.6 `PUT /channels/{channel_id}/read-state`

- JWT + `can_read`; body `{"message_id":"<uuid>"}`.
1. Check active message (`get_message` filters deleted); absent → 404 `"Message not found"`.
2. Check requested channel; mismatch → 400 `"Message does not belong to this channel"` (not 404).
3. Atomic `INSERT ... ON CONFLICT (user_id, channel_id) DO UPDATE SET last_read_message_id = EXCLUDED..., updated_at = NOW()` with monotonic condition `(incoming.created_at, incoming.id) > (current.created_at, current.id)`.
4. If upsert returns nothing, reload existing state.
- `200 ReadState`; errors 400/401/403/404/502/503; 500 `"Failed to update read state"` / `"Failed to retrieve read state"` by step.
- Already deleted message rejected; existing read state pointing at later-deleted message remains valid for unread counts.

### 6.7 `GET /channels/{channel_id}/unread-count`

- JWT + `can_read`.
- Count non-deleted channel messages; no state means all, otherwise strictly greater `(created_at, id)` than `last_read_message_id` tuple.
- `200 {"unread_count": 3}`; errors 401/403/404/502/503; 500 `"Failed to retrieve unread count"`.

## 7. Real-time Publication (gRPC Client)

- `MESSAGE_CREATE`: `RealtimeEvent::MessageCreate(MessageCreated { id, channel_id, author_id, content, created_at })`.
- `MESSAGE_DELETE`: `RealtimeEvent::MessageDelete(MessageDeleted { message_id, channel_id })`.
- `payload_json` serializes `RealtimeEvent` (see [contracts](contrats.md)); `trace_parent = String::new()`.
- Only `Target::ChannelId(channel_id.to_string())`.
- `delivered=false` → `"Event delivery failed"`, caller warning; HTTP unaffected.
- No replay or recovery; failed event lost, persisted message remains readable through HTTP history.

## 8. Observability and Lifecycle

- Empty/absent OTLP endpoint: `tracing_subscriber::fmt`, `RUST_LOG` or `info`, default text logs. Otherwise `shared_telemetry::init_telemetry("chat_service", endpoint)`.
- DB-aware `/health`, no `/ready` on `main`.
- No graceful shutdown (`axum::serve(listener, app).await`).
- Startup `database::migrate`.
- No incoming gRPC server (client only).

## 9. Status Matrix

| Item | Status | Note |
|---|---|---|
| Create/history/soft delete | Implemented (`main`) | Untrimmed content, max 2000 characters |
| Internal permission checks | Implemented | Synchronous HTTP per request |
| Monotonic read state/unread | Implemented | GET state may return `null` |
| gRPC publication | Implemented | Best effort, no retries/outbox |
| Author/moderator deletion | Implemented | Soft delete |
| DB health check | Implemented | No separate `/ready` |
| OTLP | Partial | Env not in Compose |
| Uniform JSON errors | Not implemented | Plain text |
| `/ready` and graceful shutdown | Designed, not delivered (`objectif`) | Added there |
| Reconnection/event retries | Not implemented | Warning on failure |

## 10. Verifiable Acceptance Criteria

1. Blank/whitespace message → 400 `"Message cannot be empty"`; 2001 characters → 400 `"Message is too long"`.
2. 2000 characters accepted untruncated; leading/trailing spaces preserved in returned content.
3. History limit 0 or 101 → 400 `"Invalid history limit"`; no limit returns up to 50 active newest-first messages.
4. Author DELETE → 204, message hidden from history, MESSAGE_DELETE published; repeat → 404 `"Message not found"`.
5. Non-author ordinary member DELETE → 404 `"Message not found"`.
6. PUT read state to other-channel message → 400 `"Message does not belong to this channel"`; older message does not regress state.
7. No read state → unread count equals all non-deleted channel messages.
8. Community stopped → authenticated `/channels/*` requests return 503 `"Community Service unavailable"`.
