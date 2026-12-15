# ADR-006 — Real time: WebSocket on community, Redis Pub/Sub and gRPC

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

Messages and typing must be broadcast instantly to channel members. `chat_service` writes messages, but `community_service` knows channels and memberships and is the natural WebSocket entry point. Multiple `community_service` instances must be possible without all WebSocket sessions residing on one machine.

## Decision

- Serve **`GET /ws`** from `community_service` using an `op`/`d` JSON protocol (`HELLO`, `IDENTIFY`, `READY`, `SUBSCRIBE`, `UNSUBSCRIBE`, `HEARTBEAT`, `HEARTBEAT_ACK`, `TYPING_START`, `PRESENCE_UPDATE`, `DISPATCH`, `ERROR`).
- Maintain local sessions in an in-memory `ConnectionHub` (`DashMap<Uuid, ClientSession>` and `channel_id → sessions` index).
- Broadcast channel events using **Redis Pub/Sub** (`channel:{uuid}`): each `community_service` instance runs `PSUBSCRIBE channel:*` and redistributes locally.
- Expose a **gRPC `realtime.v1.RealtimeService`** server in `community_service` on `:50051` (`GRPC_ADDR`): `PublishEvent`, `GetPresences`, `DisconnectUser`. `chat_service` is the client and publishes `MessageCreate`/`MessageDelete` events on a **best-effort** basis.
- Store presence in **Redis** (`presence:{user_id}`, JSON status and `updated_at`, 45 s TTL, deletion for `OFFLINE`) and expose `GET /api/communities/{id}/presences` for HTTP polling.
- Authenticate WebSockets with JWT in the `IDENTIFY` frame rather than the handshake; authenticate gRPC using `x-internal-token`.

## Alternatives Considered

- **WebSocket in `chat_service`**: would require `chat_service` to query `community_service` for every subscription and handle roles in real time.
- **SSE stream**: simpler but unidirectional; typing, presence and client commands require bidirectional communication.
- **Message broker (NATS, RabbitMQ, Kafka)**: better durability and routing, but an extra component not available in the educational environment; Redis was already required for rate limiting.
- **Sticky sessions without Pub/Sub**: fails when producer and session are on different instances.
- **WebSocket handshake header/cookie authentication**: cleaner, but complicates the Angular client and was not selected.

## Consequences

### Positive

- `chat_service` remains an event producer unaware of sockets; `community_service` is the sole connection manager.
- Redis Pub/Sub supports multi-instance distribution of channel events.
- The JSON protocol is simple and readable, shared through `shared_contracts`.

### Negative / Risks

- **Non-distributed local state**: `Target::UserId` and `DisconnectUser` reach only sessions on the receiving instance; `Target::GuildId` is unimplemented (log only, `delivered=true`).
- **Unreliable multi-session presence**: one key per user; closing one session sets the user `OFFLINE` even if other sessions exist.
- **No presence broadcast**: `PresenceUpdate` exists but is never emitted; frontend polls every 10 s.
- **Best-effort delivery**: no outbox or retry; events may be lost if gRPC or Redis fails.
- **Pub/Sub listener without reconnection**: Redis interruption leaves the instance without distribution until restart.
- **WS security**: repeated `IDENTIFY` may change the session user; `UNSUBSCRIBE` and `TYPING_START` do not recheck permissions.
- Event contracts differ between `main` (PascalCase) and `objectif` (SCREAMING_SNAKE_CASE and enriched fields): see RFC-005.
