# RFC-004 — Real time: WebSocket, presence and gRPC

- **Status**: Accepted (retrospective documentation of `main` and convergence proposals)
- **Date**: 2026-12-15
- **Scope**: `community_service` (WebSocket, hub, presence, Pub/Sub, gRPC), `chat_service` (gRPC client), `front` (`RealtimeService`, polling)

## Summary

Real time on `main` uses WebSocket (`GET /ws`) in `community_service`, Redis Pub/Sub for multi-instance channel events and gRPC `realtime.v1.RealtimeService` called by `chat_service`. Redis presence is polled via HTTP by the frontend. See [protocol and sequences](../architecture/temps-reel.md) and [event contracts](../specifications/contrats.md).

## Current Behavior (`main`)

- Application handshake: `GET /ws` → `HELLO {heartbeat_interval_ms: 30000}`, client `IDENTIFY {token}` (RS256 JWT in payload, not header) → `READY {user_id}`; then `SUBSCRIBE`/`UNSUBSCRIBE {channel_id}`, `HEARTBEAT`/`HEARTBEAT_ACK`, `TYPING_START {channel_id}`, `PRESENCE_UPDATE {status}`.
- Subscription SQL checks active channel/community and role (`standard`: member; `moderator_only`: owner/moderator); failure sends `ERROR` without closing.
- Redis `presence:{user_id}` JSON `status` SCREAMING_SNAKE_CASE and `updated_at`, 45 s TTL, deleted for `OFFLINE`; server read timeout 45 s, heartbeat announced at 30 s; `touch_heartbeat` extends or recreates `ONLINE`.
- Chat → gRPC `PublishEvent` → community Redis `channel:{uuid}` → each instance `PSUBSCRIBE channel:*` → `hub.broadcast_to_channel` → `DISPATCH {event}`.
- gRPC `PublishEvent` targets `ChannelId`, `UserId`, `GuildId`; `GetPresences`, `DisconnectUser`; startup-loaded `x-internal-token`.
- The original RFC describes `RealtimeService` as handling backoff reconnection, heartbeat and subscriptions; the chat also polls `unread-count` and `presences` every 10 s; typing throttled every 2 s and displayed for 5 s.

## Gaps and Limitations

| # | Limitation | Proposal |
|---|---|---|
| 1 | Separate JWT validator (`ws::session::load_jwt_validator`) defaults `auth_service`/`mario_chat` | Reuse `Config` validator (`mario-chat-auth`/`mario-chat-services`); test defaults |
| 2 | Repeated `IDENTIFY` changes session identity | Reject second identification (`ERROR` or close) |
| 3 | One presence key: closing one session sets `OFFLINE` despite other active sessions | Count sessions (`SADD presence_sessions:{user_id} session_id`, per-session TTL/heartbeat); remove only last session |
| 4 | `PresenceUpdate` never emitted | Publish on presence or user's community channels on transitions; frontend consumes |
| 5 | No Pub/Sub listener reconnection | Exponential backoff and resync; degraded readiness on listener failure |
| 6 | `Target::GuildId` logs only, `delivered=true` | Community fan-out via channel index or `delivered=false`/`UNIMPLEMENTED` |
| 7 | `Target::UserId`/`DisconnectUser` local only | Redis control event (`user:{id}` / `control`) consumed by all instances or session registry |
| 8 | `DisconnectUser` does not close socket | Send `Close`/notification and cancel read token |
| 9 | `trace_parent` and `event_type` ignored | W3C context propagation; route by event type or typed contract |
| 10 | Best-effort events without retries | Chat outbox and idempotent consumer, or bounded retry and failure metric |
| 11 | `UNSUBSCRIBE`/`TYPING_START` do not recheck permissions | Role/kick-invalidated cache or periodic rechecks |
| 12 | No frame size/rate limits | Limit WS frame size; throttle typing on server |
| 13 | `mpsc` buffer 128, `try_send` drops when full | Explicit slow-consumer policy: disconnect or bounded buffer with metric |
| 14 | 10 s presence/unread polling | Replace with presence events and push unread counts or client calculation |
| 15 | Event contract differs from `objectif` | See RFC-005 |

## Proposed Convergence Plan

### Step 1 — Critical Fixes (No Contract Change)

1. Unify JWT validator.
2. Reject second `IDENTIFY`.
3. Track presence sessions; delete `presence:{user_id}` only for last session.
4. Return `UNIMPLEMENTED` for unsupported guild target rather than reporting delivery.
5. Actively close session on `DisconnectUser`.
6. Reconnect Pub/Sub listener.

### Step 2 — Reliable Multi-instance Distribution

7. Redis control channel for `Target::UserId`/`DisconnectUser` or distributed session registry.
8. Propagate `trace_parent`; adopt message outbox.
9. Publish `PresenceUpdate` (user/community channel), remove frontend polling.

### Step 3 — Security and Robustness

10. Frame limits, typing rate limiting, permission revalidation after role changes (event or short TTL).
11. WebSocket integration tests: handshake, allowed/denied subscriptions, heartbeat/timeout, multiple sessions, reconnection.
12. Metrics: active sessions, buffer sizes, published/dropped events, gRPC duration.

## Alternatives Considered

- WebSocket in chat: simpler publication but subscription permission calls and reverse coupling.
- Durable broker (NATS JetStream, Kafka): reliable multi-instance delivery but heavy locally; Redis already present.
- Handshake header/cookie auth: removes `IDENTIFY` issue, but native browser WS cannot set custom headers; ephemeral ticket flow needed.
- SSE + HTTP: simpler, unidirectional and insufficient for typing/presence.

## Open Questions

- Redis channel per user (`user:{uuid}`) or single control channel filtered locally?
- What delivery guarantee is required (best effort or outbox)?
- On role changes, close disallowed subscriptions immediately or wait until reconnect?
