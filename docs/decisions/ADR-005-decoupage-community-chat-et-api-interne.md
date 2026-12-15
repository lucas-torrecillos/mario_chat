# ADR-005 — Community/chat separation and internal permissions API

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

Communities, channels, roles and memberships belong to `community_service`; messages, history and read states belong to `chat_service`. To decide whether a user can read, post or moderate a message, `chat_service` needs roles and channel visibility without owning those tables.

## Decision

- Strictly separate responsibilities:
  - `community_service` owns `communities`, `community_members`, `channels` and decides permissions;
  - `chat_service` owns `messages`, `read_states`, paginated history and unread counters.
- Expose **internal endpoints** in `community_service` protected by `x-internal-token`:
  - `GET /internal/channels/{channel_id}/permissions/{user_id}`: returns `{community_id, channel_id, user_id, is_member, role, can_read, can_post, can_moderate_messages}`;
  - `GET /internal/communities/{community_id}/members/{user_id}`: returns `{is_member, role}` (present on `main`, not called by `chat_service`).
- Compute permissions as follows:
  - `is_member` = existing membership, non-deleted channel and community;
  - `is_staff` = role `owner` or `moderator`;
  - `can_read = is_member && (visibility == standard || is_staff)`;
  - `can_post = can_read && (type == discussion || is_staff)`;
  - `can_moderate_messages = is_staff`.
- `chat_service` calls the permissions endpoint **before every operation** (creation, history, deletion, read state, unread count) with a `reqwest` client (2 s connection / 5 s request timeouts) and header `x-internal-token = INTERNAL_SERVICE_TOKEN`. It additionally checks the response `channel_id` and `user_id` against the request.
- Map failures: community 404 → `404 Channel not found`; 401/403 (on `objectif`) or other status → `502`; unavailable connection → `503 Community Service unavailable`.
- Protect internal HTTP routes with middleware that reads `INTERNAL_SERVICE_TOKEN` **on every request** and compares in constant time; protect gRPC with an interceptor loading the token **at startup**.

## Alternatives Considered

- **Include roles in JWT**: saves a call but increases token size, delays role changes until expiry and reveals membership in every community.
- **Duplicate roles in `messaging_db`**: removes synchronous calls but requires complex synchronization (events/outbox) and two sources of truth.
- **Shared database with joins**: contradicts ADR-002 and ownership separation.
- **Chat calls public `/communities/...` API**: mixes user and service traffic and requires propagating the user's identity.

## Consequences

### Positive

- One source of truth for roles and permissions; `chat_service` stores no roles.
- `/internal/*` routes are not exposed through Traefik (but remain reachable from the Docker network and, on `main`, through the published `community_service` port).
- Permission responses are checked against the request, reducing routing errors.

### Negative / Risks

- **Synchronous coupling**: every messaging request depends on `community_service` availability; failures return `503`/`502` in chat.
- **Latency**: one additional HTTP round trip per operation, no cache.
- **Token duplication**: `INTERNAL_SERVICE_TOKEN` is read on every HTTP request but fixed at gRPC startup; hot rotation desynchronizes HTTP and gRPC.
- **Attack surface**: `auth_service:8081` and `community_service:8082` are published on the host on `main`; the internal token must be strong, yet `.env.example` leaves it empty.
- `/internal/*` routes return `community_service`'s `ProblemDetails` format; `chat_service` reads only the status and permissions JSON body.
