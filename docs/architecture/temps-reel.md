# Architecture — Real Time

This document describes the real-time chain implemented on `main`: client WebSocket, session hub, Redis presence and Pub/Sub, and the gRPC `RealtimeService`. Known limitations are collected below.

## 1. Overview

```mermaid
flowchart LR
    subgraph Client["Browser"]
        WS["RealtimeService Angular\nWebSocket /ws"]
        Poll["HTTP polling every 10 s\nunread counts + presence"]
    end

    subgraph CS["community_service"]
        Handler["ws/session.rs\nhandle_socket"]
        Hub["ConnectionHub\nin-memory DashMap"]
        Presence["PresenceManager"]
        PubSubBus["PubSubBus (PUBLISH)"]
        Listener["run_pubsub_listener\nPSUBSCRIBE channel:*"]
        GRPC["RealtimeGrpcService :50051"]
    end

    R[(Redis)]

    WS -->|"HELLO / IDENTIFY / SUBSCRIBE\nHEARTBEAT / TYPING_START"| Handler
    Handler --> Hub
    Handler --> Presence
    Handler --> PubSubBus
    PubSubBus -->|"channel:{uuid}"| R
    R -->|"channel:*"| Listener
    Listener --> Hub
    Hub -->|"DISPATCH"| WS
    Poll -->|"GET /api/channels/{id}/unread-count\nGET /api/communities/{id}/presences"| CS
    GRPC -->|"PUBLISH channel:{uuid}"| PubSubBus
    GRPC -->|"local sessions Target::UserId"| Hub
    GRPC -->|"read presence"| Presence
    GRPC -.->|"DisconnectUser"| Hub
```

- `community_service` serves `GET /ws` (no `/api`, unchanged by Traefik).
- Chat produces message events, sends them via gRPC to community, which publishes to Redis and redistributes to subscribed WebSocket sessions.
- `ConnectionHub` is instance-local; only Redis Pub/Sub synchronizes channel events between instances.

## 2. WebSocket Protocol

Implementation: `back/community_service/src/ws/protocol.rs`, `ws/session.rs`.

JSON envelope `{"op": "...", "d": ...}`; tag `op`, content `d`.

### 2.1 Client → Server

| `op` | `d` | Effect |
|---|---|---|
| `IDENTIFY` | `{"token":"<access JWT>"}` | Validate RS256 JWT, associate session with `sub`, set ONLINE, send READY |
| `SUBSCRIBE` | `{"channel_id":"<uuid>"}` | SQL checks active channel/community and read permission; add local subscription |
| `UNSUBSCRIBE` | `{"channel_id":"<uuid>"}` | Remove local subscription without extra check |
| `HEARTBEAT` | Absent or `null` | Extend presence TTL (`EXPIRE 45` or recreate ONLINE); HEARTBEAT_ACK |
| `TYPING_START` | `{"channel_id":"<uuid>"}` | Requires session subscription; publishes `TypingStart` on `channel:{channel_id}` |
| `PRESENCE_UPDATE` | `{"status":"ONLINE\|IDLE\|DND\|OFFLINE"}` | Update Redis presence; no broadcast to other clients |

### 2.2 Server → Client

| `op` | `d` | Timing |
|---|---|---|
| `HELLO` | `{"heartbeat_interval_ms":30000}` | Immediately upon opening, before auth |
| `READY` | `{"user_id":"<uuid>"}` | Valid IDENTIFY |
| `HEARTBEAT_ACK` | Absent | HEARTBEAT response |
| `DISPATCH` | `{"event": {...}}` | Channel/user event; optional `extra` never set on `main` |
| `ERROR` | `{"message":"..."}` | Protocol error, invalid JWT, denied access etc.; socket not closed |

Example message dispatch:

```json
{
  "op": "DISPATCH",
  "d": {
    "event": {
      "type": "MessageCreate",
      "payload": {
        "id": "uuid",
        "channel_id": "uuid",
        "author_id": "uuid",
        "content": "Hello",
        "created_at": "2026-12-15T10:00:00Z"
      }
    }
  }
}
```

`RealtimeEvent` variants on `main`: `PresenceUpdate`, `TypingStart`, `MessageCreate`, `MessageDelete` (PascalCase, no `rename_all`). `MessageDelete` has `message_id` and `channel_id`. See [contracts](../specifications/contrats.md) and comparison with `objectif`.

## 3. Session Lifecycle

### 3.1 Connection and Authentication

1. GET `/ws` upgrades; HELLO sent via session `mpsc` (buffer 128).
2. Read loop expects text, Ping/Pong or Close; 45 s `HEARTBEAT_TIMEOUT_SECS` closes idle sessions.
3. IDENTIFY validates JWT using `state.jwt_validator`; saves user, calls `hub.set_user`, sets ONLINE, sends READY.
4. A second IDENTIFY is accepted and changes session user.

**Separate JWT validator:** `community_service/src/main.rs` creates `Config` validator then overwrites it with `ws::session::load_jwt_validator().map(Arc::new)`. Reads `JWT_PUBLIC_KEY_PEM` or `JWT_PUBLIC_KEY_PATH`, defaults `JWT_ISSUER=auth_service`, `JWT_AUDIENCE=mario_chat` rather than service defaults (`mario-chat-auth`/`mario-chat-services`). HTTP `AuthUser` uses the same optional validator. Without explicit issuer/audience or readable key, HTTP and WS may reject otherwise valid tokens; Compose supplies values and masks this locally.

### 3.2 Channel Subscription

SQL simultaneously verifies:

```sql
SELECT EXISTS(
  SELECT 1
  FROM channels ch
  JOIN communities co ON co.id = ch.community_id
  LEFT JOIN community_members cm
    ON cm.community_id = ch.community_id AND cm.user_id = $2
  WHERE ch.id = $1
    AND ch.deleted_at IS NULL
    AND co.deleted_at IS NULL
    AND (
      (ch.visibility = 'moderator_only' AND cm.role IN ('owner', 'moderator'))
      OR (ch.visibility = 'standard' AND cm.user_id IS NOT NULL)
    )
)
```

- Success has no acknowledgement; failure sends ERROR.
- SUBSCRIBE idempotent in session HashSet.
- UNSUBSCRIBE removes local subscription even if absent.
- TYPING_START requires existing subscription but no renewed SQL check.

### 3.3 Heartbeat and Closure

- `HELLO.heartbeat_interval_ms = 30000`; client sends HEARTBEAT at that interval.
- All text frames (including invalid frames), Ping and Pong reset 45 s read timeout.
- Close/read error/timeout: `hub.unregister(session_id)` removes session/subscriptions; identified user set Offline, deleting `presence:{user_id}`.
- Writer task awaited at most two seconds.

### 3.4 Presence

Implementation: `back/community_service/src/presence/mod.rs`.

- Key `presence:{user_id}`.
- ONLINE/IDLE/DND JSON `{"status":"<SCREAMING_SNAKE_CASE>","updated_at":"<RFC3339>"}` with `SET EX 45`.
- OFFLINE: DEL key.
- Missing key or invalid JSON → `{"status":"OFFLINE","updated_at":<now>}`.
- `touch_heartbeat`: `EXPIRE 45` if present, otherwise recreates ONLINE; expired IDLE/DND returns ONLINE at next heartbeat.
- No WS presence broadcast on `main`; frontend periodically polls `GET /api/communities/{id}/presences`.

## 4. Redis Pub/Sub

Implementation: `back/community_service/src/pubsub/mod.rs`.

- Topic `channel:{channel_id}`, payload `{"event":<RealtimeEvent>}`.
- Each community instance starts `run_pubsub_listener`: `PSUBSCRIBE channel:*`, parse topic UUID, `hub.broadcast_to_channel(channel_id, DISPATCH{event})`.
- Local delivery `try_send` to session `mpsc`; full 128-message buffer drops event with warning, no backpressure.
- Initial connection/PSUBSCRIBE failure logs and permanently returns; later stream interruption also ends task without restart.

## 5. gRPC `RealtimeService`

Implementation: `back/community_service/src/grpc/mod.rs`, `back/proto/realtime.proto`, client `back/chat_service/src/realtime.rs`.

- `GRPC_ADDR` default `0.0.0.0:50051`, unpublished by Compose on `main`.
- Interceptor reads `x-internal-token` (also `Authorization: Bearer` on `objectif`) and compares to startup-loaded `INTERNAL_SERVICE_TOKEN`. Empty rejects all.
- `PublishEvent`: deserialize `payload_json` to `RealtimeEvent`; `event_type` unused for routing/serialization.
  - `Target::ChannelId(uuid)`: publish `channel:{uuid}`, return `delivered: true`.
  - `Target::UserId(uuid)`: DISPATCH to local user sessions only.
  - `Target::GuildId`: debug log only, no broadcast, still `delivered: true`.
  - `trace_parent` ignored.
- `GetPresences`: read Redis for each UUID; return proto status and `updated_at_unix`; invalid UUID → `INVALID_ARGUMENT`.
- `DisconnectUser`: remove local user sessions and count `sessions_closed`; no Close frame or wakeup of read loop; socket may remain until timeout.

Chat client:
- `connect_lazy()` at startup to `REALTIME_SERVICE_URL` (default `http://127.0.0.1:50051`), 2 s / 5 s timeouts.
- `publish_event` serializes, adds `x-internal-token`, calls `PublishEvent`; errors if RPC fails or `delivered=false`.
- Best effort: `create_message` and `delete_message` log warnings and still return 201/204; no retry queue/outbox.

## 6. Known Limitations on `main`

| # | Observation | Impact | Reference |
|---|---|---|---|
| 1 | Separate JWT validator defaults `auth_service` / `mario_chat` | Missing env can reject valid HTTP and WS tokens | `main.rs`, `ws/session.rs::load_jwt_validator` |
| 2 | Repeated IDENTIFY changes user | Authenticated session identity can change | `ws/session.rs` |
| 3 | One presence key, no session count | Closing one tab sets user offline despite others | `ws/session.rs`, `presence/mod.rs` |
| 4 | Presence updates not broadcast | Others see changes only on next HTTP poll (10 s) | `ws/session.rs`, contract |
| 5 | No Redis Pub/Sub listener reconnect | Channel events stop reaching instance after failure | `pubsub/mod.rs` |
| 6 | Guild target unimplemented, delivered=true | False positive | `grpc/mod.rs` |
| 7 | User target/disconnect local only | Incomplete multi-instance behavior | `grpc/mod.rs`, `ws/mod.rs` |
| 8 | Disconnect does not actively close | Delayed until timeout (45 s) or client closes | `ws/mod.rs::disconnect_user` |
| 9 | Trace parent/event type ignored | No distributed trace propagation or type routing | `grpc/mod.rs` |
| 10 | Best-effort message events | Outage loses live event; reload history | `chat_service/src/api.rs`, `realtime.rs` |
| 11 | No permission recheck on unsubscribe/typing | Kicked member may retain subscription until session ends | `ws/session.rs` |
| 12 | No explicit inbound frame size/rate limit | Large frames or typing spam | `ws/session.rs` |

Convergence is addressed in [RFC-004](../rfc/RFC-004-temps-reel.md) and [technical debt](../plans/ecarts-documentation-et-dette.md).
