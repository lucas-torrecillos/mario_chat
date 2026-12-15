# Specification — `community_service`

- **Overall status**: Implemented (`main`) with limitations and several counterintuitive behaviors documented below.
- **Sources**: `back/community_service/src/*`, `back/community_service/migrations/*`, `back/shared/contracts/src/lib.rs`, `back/proto/realtime.proto`.
- **Related documents**: [RFC-002](../rfc/RFC-002-communautes-roles-salons-invitations.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [real time](../architecture/temps-reel.md), [data model](../architecture/modele-donnees.md), [security](../architecture/securite.md).

The service combines three roles:

1. HTTP API for communities, members, invitations, channels and presence.
2. Internal API consumed by `chat_service` (`x-internal-token`).
3. Real-time server: WebSocket `/ws`, Redis presence, Redis Pub/Sub and gRPC `RealtimeService`.

The [real-time architecture](../architecture/temps-reel.md) details the protocol and gRPC; this specification defines HTTP contracts, business rules and statuses.

## 1. Configuration

### 1.1 `Config` Fields (`Config::from_env`)

| Variable | Required | Default | Role |
|---|---|---|---|
| `HOST` | No | `0.0.0.0` | HTTP bind address |
| `PORT` | No | `8082` | HTTP port |
| `DATABASE_URL` | Yes | — | PostgreSQL `community_db` |
| `JWT_PUBLIC_KEY_PEM` | Yes | — | JWT verification public key |
| `JWT_ISSUER` | No | `mario-chat-auth` | Expected issuer (HTTP) |
| `JWT_AUDIENCE` | No | `mario-chat-services` | Expected audience (HTTP) |

### 1.2 Variables Read Outside `Config`

| Variable | Required | Default | Location / role |
|---|---|---|---|
| `REDIS_URL` | No | `redis://127.0.0.1:6379` | `main.rs`: presence, Pub/Sub, `/ready` |
| `GRPC_ADDR` | No | `0.0.0.0:50051` | `main.rs`: gRPC server address |
| `INTERNAL_SERVICE_TOKEN` | Not in `Config` | Empty string | Internal HTTP middleware and gRPC interceptor, constant-time comparison |
| `OTLP_ENDPOINT` | No | Disabled | `main.rs`: nonempty initializes OpenTelemetry, otherwise JSON logs |
| `RUST_LOG` | No | `info` | JSON log filter without OTLP |
| `JWT_PUBLIC_KEY_PATH` | No | — | `ws::session::load_jwt_validator` fallback if PEM env absent |

**Critical point (`main`): two JWT validators.** `main.rs` constructs a validator from `Config` with defaults `mario-chat-auth` / `mario-chat-services`, then overwrites it with `ws::session::load_jwt_validator()`. The latter reads `JWT_PUBLIC_KEY_PEM` or `JWT_PUBLIC_KEY_PATH` and defaults to `auth_service` / `mario_chat`. Both WebSocket and HTTP `AuthUser` use the replacement. Compose supplies explicit issuer/audience, masking the discrepancy; local startup without these variables may fail verification. See [technical debt](../plans/ecarts-documentation-et-dette.md).

No CORS configured in `community_service` on `main`.

## 2. Data Model (`community_db`)

PostgreSQL enums: `community_role` (`owner`, `moderator`, `member`), `channel_type` (`discussion`, `announcement`), `channel_visibility` (`standard`, `moderator_only`).

### `communities`

| Column | Constraint |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `name` | `VARCHAR(100)`, trimmed length CHECK 2..100 |
| `description` | `TEXT`, length CHECK ≤1000 |
| `icon_key` | `VARCHAR(64) NOT NULL DEFAULT 'mushroom'` |
| `is_public` | `BOOLEAN NOT NULL DEFAULT TRUE` |
| `invite_code` | `VARCHAR(16) UNIQUE NULL` |
| `owner_id` | `UUID NOT NULL`, no cross-database user FK |
| `deleted_at` | `TIMESTAMPTZ NULL` (soft delete) |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

### `community_members`

- Composite primary key `(community_id, user_id)`; community FK to `communities(id) ON DELETE CASCADE`.
- `role community_role NOT NULL DEFAULT 'member'`; `joined_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`.
- No FK to `identity_db.users`; user ID accepted without an existence check in auth DB.

### `channels`

| Column | Constraint |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `community_id` | FK to `communities(id) ON DELETE CASCADE` |
| `name` | `VARCHAR(64)`, regex CHECK `^[a-z0-9][a-z0-9-]{0,62}[a-z0-9]?$` |
| `channel_type` | `channel_type NOT NULL DEFAULT 'discussion'` |
| `visibility` | `channel_visibility NOT NULL DEFAULT 'standard'` |
| `position` | `INTEGER NOT NULL DEFAULT 0` |
| `deleted_at` | `TIMESTAMPTZ NULL` (soft delete) |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

Partial unique index on `(community_id, name)` for active channels (`deleted_at IS NULL`), plus ordering index.

## 3. Cross-cutting Rules

### 3.1 HTTP Authentication (`AuthUser`)

`Authorization: Bearer <token>` required on every `/communities*`, `/invites*`, `/channels*` and presence route. Even the public directory `GET /communities` requires JWT on `main`, despite the result being independent of the caller.

401 ProblemDetails errors:
- Missing header: `"Missing Authorization header"`.
- Wrong scheme: `"Invalid Authorization scheme"`.
- Missing validator: `"JWT validator not initialized"`.
- Invalid/expired JWT: `"Invalid or expired token"`.

### 3.2 Error Format (`ProblemDetails`)

```json
{
  "type": "https://mario-chat.local/errors/{bad-request|unauthorized|forbidden|not-found|conflict|internal}",
  "title": "Bad Request | Unauthorized | Forbidden | Not Found | Conflict | Internal Server Error",
  "status": 400,
  "detail": "message"
}
```

- 500 detail always `"An unexpected error occurred"`; actual error logged via `tracing::error!`.
- `sqlx::Error::RowNotFound` → 404 `"Resource not found"`.
- Other SQL violations (including 23505 or 22001 for long icon key) generally yield generic 500, not consistent 409 mapping. Channel repository has a specific duplicate-name mapping.

### 3.3 Roles and Permissions

| Role | Summary of rights |
|---|---|
| `owner` | All: update/delete community, manage roles/channels, kick moderators/members, regenerate and view invitation |
| `moderator` | Manage channels, regenerate invitation, kick regular members, view private invite code, moderate messages |
| `member` | Read community/standard channels, post in discussion channels, view members, publish presence |

Owner assigned at community creation; cannot be removed or transferred by `update_role`.

### 3.4 Private Communities and `invite_code`

- Generated only for private creation: `Uuid::new_v4().simple().to_string()[..8].to_uppercase()` (eight uppercase hexadecimal characters).
- `CommunityResponse.invite_code` uses `skip_serializing_if = "Option::is_none"`; omitted when None.
- Code exposed only for private community to owner/moderator and only in detail/create/update responses.
- Hidden in public directory and `/communities/me` or `/communities/mine`, even for owner.
- Gap: public→private PATCH does not generate a code; regenerate also works on public communities and writes a code.

### 3.5 `role` in Community Responses

- Detail GET computes caller role only for private communities when caller is a member. Public detail omits role even for owner.
- `/communities/me` and `/communities/mine` always populate role for each joined community.
- Public directory includes neither role nor invitation code.

## 4. Public HTTP Endpoints (User JWT)

### 4.1 Communities — `api/communities.rs`

| Method | Route | Auth | Success |
|---|---|---|---|
| POST | `/communities` | JWT | 201 `CommunityResponse` |
| GET | `/communities?cursor=&limit=` | JWT | 200 `PaginatedCommunitiesResponse` |
| GET | `/communities/me` | JWT | 200 `Vec<CommunityResponse>` |
| GET | `/communities/mine` | JWT | 200 `Vec<CommunityResponse>` (exact alias of `/me`) |
| GET | `/communities/{id}` | JWT | 200 `CommunityResponse` |
| PATCH | `/communities/{id}` | JWT owner | 200 `CommunityResponse` |
| DELETE | `/communities/{id}` | JWT owner | 204 soft delete |

#### `POST /communities`

`CreateCommunityRequest` body:

```json
{
  "name": "Mushroom Kingdom",
  "description": "The plumbers' community",
  "icon_key": "mushroom",
  "is_public": true
}
```

- Defaults: description empty, public true, icon `mushroom`. Icon is not validated on `main` (length or whitelist); >64 characters leads to SQL 22001 and generic 500.
- Name trimmed, 2..100 Unicode characters (`chars().count()`); otherwise `400 "Community name must be between 2 and 100 characters"`.
- Description ≤1000 characters, stored untrimmed; otherwise `400 "Community description must be at most 1000 characters"`.
- Transaction inserts community, caller as owner, `general` channel (discussion, standard, position 0). Private creation generates invite code.
- Response 201 with owner role and code if private.

#### `GET /communities` (Public Directory)

- Optional `cursor` and `limit` (default 20, clamped to 1..50 rather than rejected).
- Active public communities only, ordered `created_at DESC, id DESC`.
- Cursor `"<RFC3339>|<uuid>"` (e.g. `2026-12-15T10:00:00+00:00|<uuid>`). 400 for missing pipe `"Invalid pagination cursor"`, invalid timestamp `"Invalid cursor timestamp"`, invalid UUID `"Invalid cursor id"`.
- Read limit+1 rows; `next_cursor` non-null only if more results, formatted `created_at.to_rfc3339() + "|" + id`.
- `PaginatedCommunitiesResponse { items: CommunityResponse[], next_cursor: Option<String> }`; no role/code, member count computed per request.

#### `GET /communities/me` and `GET /communities/mine`

Returns active communities of which caller is a member; role populated, invite code omitted.

#### `GET /communities/{id}`

- Missing/deleted → `404 "Community not found"`.
- Private and caller neither owner nor member → `403 "Private community access denied"`.
- Public accessible to any authenticated user; role absent.

#### `PATCH /communities/{id}`

- Non-owner → `403 "Only the community owner can update community settings"`; missing/deleted → 404 first via `get_by_id`.
- `UpdateCommunityRequest`: optional name, description, icon_key, is_public.
- Same name/description validation as creation; icon unvalidated.
- Public→private does not generate invite code.
- 200 CommunityResponse, role and possible invite code calculated for owner.

#### `DELETE /communities/{id}`

Non-owner → `403 "Only the community owner can delete this community"`; soft-delete with `deleted_at = NOW()`, 204.

### 4.2 Members, Invitations, Presence — `api/members.rs`

| Method | Route | Auth | Success |
|---|---|---|---|
| POST | `/communities/{id}/join` | JWT | 201 `MemberResponse` |
| POST | `/invites/{code}/join` | JWT | 201 `MemberResponse` |
| DELETE | `/communities/{id}/leave` | JWT | 204 |
| POST | `/communities/{id}/invite/regenerate` | Owner/mod | 200 `InviteCodeResponse` |
| GET | `/communities/{id}/members` | Member | 200 `Vec<MemberResponse>` |
| PATCH | `/communities/{id}/members/{user_id}/role` | Owner | 200 `MemberResponse` |
| DELETE | `/communities/{id}/members/{user_id}` | Owner/mod depending on target | 204 |
| GET | `/communities/{id}/presences` | Member | 200 `Vec<PresenceUpdate>` |

#### `POST /communities/{id}/join` (Public Join)

- Missing/deleted community 404.
- Private → `403 "Private communities require an invitation code"`.
- Already member → `409 "User is already a member of this community"`.
- Otherwise insert member role, 201.

#### `POST /invites/{code}/join` (Invitation Join)

- Trim and uppercase code.
- Unknown code/deleted community → `404 "Invalid invitation code"`.
- Already member → `409 "User is already a member of this community"`.
- Otherwise member role, 201. Also works on public community if a code exists.

#### `DELETE /communities/{id}/leave`

- Missing/deleted community 404.
- Not a member → `404 "User is not a member of this community"`.
- Owner → `400 "Community owner cannot leave without deleting the community"`.
- Otherwise delete membership, 204.

#### `POST /communities/{id}/invite/regenerate`

- Missing/deleted community 404.
- Nonmember → `403 "Not a member of this community"`.
- Regular member → `403 "Only owners or moderators can regenerate invitation codes"`.
- No public/private check; generates and stores new code regardless.
- 200 `InviteCodeResponse { community_id, invite_code }`.

#### `GET /communities/{id}/members`

- Nonmember → `403 "Only community members can view the member list"`.
- Order owner, moderator, member, then `joined_at ASC` within role.
- `MemberResponse { community_id, user_id, role, joined_at }`.

#### `PATCH /communities/{id}/members/{user_id}/role`

- Body `{"role": "owner" | "moderator" | "member"}` (one role value).
- Nonmember → `403 "Not a member of this community"`.
- Non-owner → `403 "Only the community owner can appoint or revoke moderators"`.
- Self-target or requested owner role → `400 "Cannot assign or modify the owner role"`.
- Missing membership → `404 "Membership not found"` via RowNotFound.
- Otherwise update and 200 MemberResponse.

#### `DELETE /communities/{id}/members/{user_id}` (Kick)

- Self-target → `400 "Use the leave endpoint instead of kicking yourself"`.
- Nonmember actor → `403 "Not a member of this community"`.
- Missing target → `404 "Target user is not a member"`.
- Owner may kick moderator/member. Moderator may kick member only; otherwise `403 "Moderators can only kick regular members"`. Other cases → `403 "Insufficient permissions to kick this member"`.
- 204 on success.

#### `GET /communities/{id}/presences`

- Reuses `list_members`, membership required (403 otherwise).
- Reads Redis for each member via `PresenceManager::get_presence`; missing/invalid key → OFFLINE and `updated_at = Utc::now()`.
- Array of `PresenceUpdate { user_id, status, updated_at }`, status SCREAMING_SNAKE_CASE (`ONLINE`, `IDLE`, `DND`, `OFFLINE`).

### 4.3 Channels — `api/channels.rs`

| Method | Route | Auth | Success |
|---|---|---|---|
| GET | `/communities/{id}/channels` | Member | 200 `Vec<ChannelResponse>` |
| POST | `/communities/{id}/channels` | Owner/mod | 201 `ChannelResponse` |
| PATCH | `/channels/{id}` | Owner/mod | 200 `ChannelResponse` |
| DELETE | `/channels/{id}` | Owner/mod | 204 soft delete |

`CreateChannelRequest`: required name, type default discussion, visibility default standard, optional position default 0. `UpdateChannelRequest`: name/type/visibility/position all optional.

#### Channel Name Validation

Trim and lowercase; 1..64 bytes; `[a-z0-9-]` only, cannot start/end with hyphen. Otherwise `400 "Channel name must be 1..64 lowercase alphanumeric or hyphen characters"`. Duplicate active name within community → partial unique index violation, repository maps to `409 "A channel with this name already exists in the community"`; check exact `channel_repo` text if different.

#### List `GET /communities/{id}/channels`

Missing/deleted community 404; nonmember `403 "Not a member of this community"`. Moderator-only hidden from regular members, visible to staff; ordered by position then creation.

#### Create / Update / Delete

- Create checks community and `require_staff`: nonmember 403 as above, regular member `403 "Only owners or moderators can manage channels"`.
- Update/delete load channel (missing/deleted → `404 "Channel not found"`) then check staff in its community.
- Delete soft-deletes, 204.
- `ChannelResponse { id, community_id, name, channel_type, visibility, position, created_at, updated_at }`.

## 5. Internal API (HTTP and gRPC)

### 5.1 Internal HTTP Authentication

`require_internal_token` on `/internal/*` reads `INTERNAL_SERVICE_TOKEN` every request. Empty → `401 "Internal service token not configured"`. Header `x-internal-token` (case-insensitive name), missing → `401 "Missing X-Internal-Token header"`, mismatch → `401 "Invalid X-Internal-Token header"`. Constant-time `constant_time_eq` (unit tested). ProblemDetails errors.

### 5.2 `GET /internal/channels/{channel_id}/permissions/{user_id}`

200 `ChannelPermissionsResponse`:

```json
{
  "community_id": "<uuid>",
  "channel_id": "<uuid>",
  "user_id": "<uuid>",
  "is_member": true,
  "role": "member",
  "can_read": true,
  "can_post": true,
  "can_moderate_messages": false
}
```

Missing/deleted channel or community → 404 via RowNotFound.

- `is_member = role.is_some()`.
- `can_read = is_member && (visibility == standard || role ∈ {owner, moderator})`.
- `can_post = can_read && (channel_type == discussion || role ∈ {owner, moderator})`.
- `can_moderate_messages = role ∈ {owner, moderator}`.

Consumed by chat for every message/read-state operation.

### 5.3 `GET /internal/communities/{community_id}/members/{user_id}`

200 `{ "is_member": bool, "role": "owner|moderator|member" | null }`. Checks non-deleted community; available for internal membership checks, not consumed by chat on `main`.

### 5.4 gRPC `RealtimeService` (`GRPC_ADDR`, Default `0.0.0.0:50051`)

See [real-time architecture](../architecture/temps-reel.md).

- `InternalTokenInterceptor` compares `x-internal-token` metadata in constant time to startup-loaded secret. Empty configuration logs warning and rejects calls as unauthenticated.
- `PublishEvent(PublishEventRequest { event_type, target, payload_json, trace_parent })`: deserialize `RealtimeEvent` or invalid_argument; ChannelId publishes Redis `channel:{uuid}`; GuildId only debug log with delivered=true (unimplemented); UserId dispatches to local sessions without closing; missing target invalid_argument; successful `PublishEventResponse { delivered: true }`. Event type and trace parent unused.
- `GetPresences(GetPresencesRequest { user_ids })` returns `GetPresencesResponse { presences: Vec<UserPresence { user_id, status, updated_at_unix }> }`.
- `DisconnectUser(DisconnectUserRequest { user_id, reason })` removes local sessions (drops sender, no WebSocket close frame) and returns `sessions_closed`.

## 6. WebSocket `/ws` (Contract Summary)

- No JWT in HTTP handshake; server first sends `HELLO { heartbeat_interval_ms: 30000 }`.
- 45 s inactivity timeout, text/Ping/Pong reset it; valid text renews counter.
- Client JSON envelope `{"op":"...", "d": {...}}`: IDENTIFY, HEARTBEAT, SUBSCRIBE, UNSUBSCRIBE, PRESENCE_UPDATE, TYPING_START.
- Server: HELLO, HEARTBEAT_ACK, READY, `DISPATCH { event, extra? }`, `ERROR { message }`.
- IDENTIFY validates JWT (see §1.2), identifies session, sets ONLINE with 45 s TTL, sends READY with user_id. Literal implementation errors (French): `"Token JWT invalide ou expiré"` (invalid/expired JWT), `"Authentification JWT indisponible côté serveur"` (server JWT authentication unavailable).
- SUBSCRIBE requires identified session and SQL channel access. Literal errors: `"Authentification requise avant Subscribe"` (authentication required), `"Accès refusé à ce salon"` (channel access denied), `"Erreur interne lors de la vérification des droits"` (internal permission check error).
- TYPING_START requires authentication and existing subscription; errors `"Authentification requise avant TypingStart"`, `"Abonnement au salon requis avant TypingStart"` (authentication/channel subscription required). Publishes TypingStart to channel topic.
- PRESENCE_UPDATE requires auth (`"Authentification requise avant PresenceUpdate"`), updates Redis (Offline deletes, other statuses TTL 45 s); Redis error `"Impossible de mettre à jour la présence"` (unable to update presence). No broadcast.
- Disconnect sets user OFFLINE despite other active sessions.
- UNSUBSCRIBE works without authentication; presence update emits no DISPATCH.
- MessageCreate/Delete from chat via gRPC then Redis Pub/Sub; listener has no automatic reconnection.

## 7. Observability and Lifecycle

- JSON `tracing_subscriber` logs (`RUST_LOG`, default info) or `shared_telemetry::init_telemetry("community_service", endpoint)` when `OTLP_ENDPOINT` nonempty.
- GET `/health` → 200 text `"Community Service is alive"`, dependency-free.
- GET `/ready`: PostgreSQL `SELECT 1` then Redis PING; 200 `"Community Service is ready"`, 503 `"Database unavailable"` or `"Redis unavailable"` (including unexpected PING response).
- Graceful HTTP shutdown on SIGINT/Ctrl+C and SIGTERM (Unix) with `with_graceful_shutdown`.
- Startup `connect_and_migrate`.

## 8. Status Matrix

| Item | Status | Note |
|---|---|---|
| Community CRUD, directory, joined communities | Implemented on `main` | Directory requires JWT |
| Public/invite join, leave, kick, roles | Implemented | |
| Invite generation/regeneration/hiding | Partial | No code on public→private; public regeneration allowed |
| Channel list/create/update/delete | Implemented | No GET single channel on `main` |
| Internal permissions/membership, constant-time token | Implemented | Per-request token read |
| Redis presence and HTTP list | Implemented | 45 s TTL, no WS broadcast |
| WebSocket, heartbeat, subscribe, typing | Implemented | See [real time](../architecture/temps-reel.md) |
| gRPC | Partial | GuildId unimplemented but delivered=true |
| Health/readiness | Implemented | Ready checks DB + Redis |
| HTTP graceful shutdown | Implemented | gRPC detached task |
| OTLP | Partial | Env not propagated by Compose |
| CORS | Not implemented | |
| GET single channel, icon validation, public regenerate rejection, split tokens, configurable CORS | Designed, not delivered (`objectif`) | See [future features](../plans/fonctionnalites-non-developpees.md) |
| Duplicate JWT validators with divergent defaults | Technical debt | See §1.2 |

## 9. Verifiable Acceptance Criteria

1. Private create → 201, eight uppercase invite characters, caller owner and general channel created.
2. Directory without JWT → 401 ProblemDetails; with JWT only active public communities, no role/invite code.
3. Public join endpoint on private community → 403 `"Private communities require an invitation code"`.
4. Moderator role PATCH → 403; owner assigning owner → 400.
5. Regular member cannot see moderator_only channels, moderator can.
6. Internal permissions without token → 401; correct token returns booleans per §5.2.
7. Redis stopped while DB responds → ready 503 `"Redis unavailable"`.
8. WebSocket immediately receives HELLO and READY after valid IDENTIFY.
