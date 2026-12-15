# Shared and Interservice Contracts

## Source of truth

- `back/shared/contracts/src/lib.rs`: shared serialized event types.
- `back/proto/realtime.proto`: gRPC `realtime.v1.RealtimeService` definitions.
- `back/community_service/src/ws/protocol.rs`: WebSocket envelopes.
- `front/src/app/core/models/` and `realtime.service.ts`: TypeScript consumers.

The following describes the submitted implementation, not a proposed alternative branch contract. Identifiers are UUID strings; JSON timestamps are UTC date-time strings.

## HTTP

Public authenticated endpoints use `Authorization: Bearer <access_token>`. The public user profile endpoint (`GET /api/users/{user_id}`) returns `id`, `username`, `avatar_key` only. Community member presence (`GET /api/communities/{id}/presences`) returns an array of `PresenceUpdate` records and requires membership.

Chat calls `GET /internal/channels/{channel_id}/permissions/{user_id}` directly on Community with `x-internal-token`. The permission response includes channel and user IDs and `can_read`, `can_post`, `can_moderate_messages`. Chat verifies the identifiers and fails closed on permission-check failures. Internal Community membership checks are also protected by the internal token.

## Real-time event JSON

Shared Rust events use a tagged envelope: `{"type":"MessageCreate","payload":{...}}`. The event type uses the exact variant name, not the uppercase gRPC metadata name.

| `type` | Payload fields |
|---|---|
| `MessageCreate` | `id`, `channel_id`, `author_id`, `content`, `created_at` |
| `MessageDelete` | `message_id`, `channel_id` |
| `TypingStart` | `channel_id`, `user_id`, `started_at` |
| `PresenceUpdate` | `user_id`, `status`, `updated_at` |

Presence status values are `ONLINE`, `IDLE`, `DND`, `OFFLINE`. The message event omits `deleted_at`; Angular adds it when inserting a live message into history. Presence is currently obtained by HTTP polling; the existence of the event variant does not guarantee a WebSocket broadcast.

## gRPC

All RPCs use metadata `x-internal-token`. `PublishEventRequest` contains a `oneof target` (`channel_id`, `guild_id`, `user_id`), `event_type`, `payload_json` bytes and `trace_parent`. Chat sends channel-targeted events with `MESSAGE_CREATE` or `MESSAGE_DELETE` in `event_type`, and the serialized shared event as `payload_json`. The trace parent is currently empty.

| RPC | Request | Response / behavior |
|---|---|---|
| `PublishEvent` | Target and serialized event | `delivered` flag; channel events go to Redis Pub/Sub, user targets are instance-local, guild target is only logged |
| `GetPresences` | Repeated `user_ids` | Repeated presence records with protobuf status enum and `updated_at_unix` (seconds) |
| `DisconnectUser` | `user_id`, `reason` | `sessions_closed`; instance-local hub |

`delivered: true` does not prove receipt by a client. Channel publication is best-effort; no durable acknowledgement exists. Missing/invalid token is rejected; malformed payload/UUIDs are rejected.

## WebSocket

Messages use an `op` discriminator and optional `d` payload. Client sends `IDENTIFY` (`token`), `HEARTBEAT`, `SUBSCRIBE` / `UNSUBSCRIBE` (`channel_id`), `PRESENCE_UPDATE` (`status`) or `TYPING_START` (`channel_id`). Server sends `HELLO` (`heartbeat_interval_ms`), `READY` (`user_id`), `HEARTBEAT_ACK`, `DISPATCH` (`event`, optional `extra`) and `ERROR` (`message`). Heartbeat interval is 30 seconds; timeout and Redis presence TTL are 45 seconds.

Example server event:

```json
{
  "op": "DISPATCH",
  "d": {
    "event": {
      "type": "MessageDelete",
      "payload": {
        "message_id": "00000000-0000-4000-8000-000000000001",
        "channel_id": "00000000-0000-4000-8000-000000000002"
      }
    }
  }
}
```

The client must identify before subscribing. Community checks permissions at subscription; continuous revocation is a known limitation. The frontend filters events to the active channel and deduplicates message creation by UUID.

## Compatibility policy (proposed)

Coordinate contract changes between service owners. Add optional fields rather than renaming required fields; introduce an explicit protocol version for incompatible changes. Test serialized fixtures across Rust and TypeScript, preserve protobuf field numbers, and deploy compatible consumers before switching producers. Do not adopt a competing branch event envelope without a migration plan. See [RFC-005](../rfc/RFC-005-contrats-evenements-et-convergence.md).
