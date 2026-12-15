# Architecture — Data Model

## 1. Principles

- **One PostgreSQL database per service** (same physical instance): `identity_db` (`auth_service` role), `community_db` (`community_service` role), `messaging_db` (`chat_service` role).
- Each service exclusively owns its schema and runs SQLx migrations at startup (`sqlx::migrate!("./migrations")`).
- **No cross-database foreign keys**: `user_id`, `community_id`, `channel_id`, `message_id` are external UUIDs verified by the application via internal calls or business rules.
- Communities, channels and messages are soft-deleted (`deleted_at`); memberships (`community_members`) are physically deleted.

## 2. `identity_db` (`auth_service`)

Migration: `back/auth_service/migrations/0001_init_auth.sql`.

```mermaid
erDiagram
    USERS {
        uuid id PK "DEFAULT gen_random_uuid()"
        varchar(255) email UK "NOT NULL"
        varchar(50) username UK "NOT NULL"
        text password_hash "NOT NULL"
        varchar(100) avatar_key "NOT NULL DEFAULT 'mario_default'"
        timestamptz created_at "NOT NULL DEFAULT NOW()"
        timestamptz updated_at "NOT NULL DEFAULT NOW()"
    }
    REFRESH_TOKENS {
        uuid id PK "DEFAULT gen_random_uuid()"
        uuid user_id FK "NOT NULL -> users.id ON DELETE CASCADE"
        text token_hash UK "NOT NULL (SHA-256 hex)"
        timestamptz expires_at "NOT NULL"
        timestamptz revoked_at "NULL"
        timestamptz created_at "NOT NULL DEFAULT NOW()"
    }
    USERS ||--o{ REFRESH_TOKENS : "owns"
```

Indexes: `idx_users_email(email)`, `idx_users_username(username)`, `idx_refresh_tokens_user_id(user_id)`, `idx_refresh_tokens_expires_at(expires_at)`.
Extension: `pgcrypto` (for `gen_random_uuid()`).

Application rules:
- Email normalized to lowercase and trimmed before insertion (PostgreSQL uniqueness is case-sensitive, but service normalizes).
- Username trimmed; global uniqueness constraint.
- `password_hash` produced by `Argon2::default()` (Argon2id PHC with random salt).
- Refresh tokens never stored in plaintext; only hexadecimal SHA-256. Rotation sets old `revoked_at = NOW()` and inserts a new token.
- A refresh token is valid if `revoked_at IS NULL AND expires_at > NOW()`.
- `updated_at` has no trigger; explicitly updated via `UPDATE ... SET updated_at = NOW()`.

## 3. `community_db` (`community_service`)

Migration: `back/community_service/migrations/0001_init_community_schema.sql`.

Enums:
- `community_role`: `owner`, `moderator`, `member`
- `channel_type`: `discussion`, `announcement`
- `channel_visibility`: `standard`, `moderator_only`

```mermaid
erDiagram
    COMMUNITIES {
        uuid id PK "DEFAULT gen_random_uuid()"
        varchar(100) name "CHECK trim length 2..100"
        text description "NOT NULL DEFAULT '' CHECK <=1000"
        varchar(64) icon_key "NOT NULL DEFAULT 'mushroom'"
        boolean is_public "NOT NULL DEFAULT TRUE"
        varchar(16) invite_code UK "NULL"
        uuid owner_id "NOT NULL (no FK to identity_db)"
        timestamptz created_at "NOT NULL DEFAULT now()"
        timestamptz updated_at "NOT NULL DEFAULT now()"
        timestamptz deleted_at "NULL"
    }
    COMMUNITY_MEMBERS {
        uuid community_id PK,FK "-> communities.id ON DELETE CASCADE"
        uuid user_id PK "no FK to identity_db"
        community_role role "NOT NULL DEFAULT 'member'"
        timestamptz joined_at "NOT NULL DEFAULT now()"
    }
    CHANNELS {
        uuid id PK "DEFAULT gen_random_uuid()"
        uuid community_id FK "NOT NULL -> communities.id ON DELETE CASCADE"
        varchar(64) name "CHECK regex lowercase/digit/hyphen"
        channel_type channel_type "NOT NULL DEFAULT 'discussion'"
        channel_visibility visibility "NOT NULL DEFAULT 'standard'"
        integer position "NOT NULL DEFAULT 0"
        timestamptz created_at "NOT NULL DEFAULT now()"
        timestamptz updated_at "NOT NULL DEFAULT now()"
        timestamptz deleted_at "NULL"
    }
    COMMUNITIES ||--o{ COMMUNITY_MEMBERS : "members"
    COMMUNITIES ||--o{ CHANNELS : "channels"
```

Indexes:
- `idx_communities_public_active(created_at DESC, id DESC) WHERE is_public = TRUE AND deleted_at IS NULL`
- `idx_community_members_user_id(user_id, joined_at DESC)`
- `uq_channels_community_name_active(community_id, name) WHERE deleted_at IS NULL` (unique active channel names)
- `idx_channels_community_order(community_id, position ASC, created_at ASC) WHERE deleted_at IS NULL`

Application rules:
- Transactional community creation inserts community, `owner` membership and `general` channel (`discussion`, `standard`, `position=0`).
- `invite_code`: generated for private creation as the first eight uppercase hexadecimal characters of a UUID v4; nullable. On `main`, public→private PATCH does not generate a code (unlike `objectif`, see [technical debt](../plans/ecarts-documentation-et-dette.md)).
- Community/channel deletion sets `deleted_at = now()`. Memberships and channels are not cascaded on soft deletion; queries filter `deleted_at IS NULL`.
- Service filters code via `resolve_invite_code`: never for public communities, nonprivileged members or lists (`allow_invite_code = false` in `list_user_communities`).

## 4. `messaging_db` (`chat_service`)

Migrations: `back/chat_service/migrations/0001_create_messages.sql` and `0002_create_read_states.sql`.

```mermaid
erDiagram
    MESSAGES {
        uuid id PK "generated by application (Uuid::new_v4)"
        uuid channel_id "NOT NULL (no FK to community_db)"
        uuid author_id "NOT NULL (no FK to identity_db)"
        text content "NOT NULL"
        timestamptz created_at "NOT NULL DEFAULT NOW() (provided by application)"
        timestamptz deleted_at "NULL (soft delete)"
    }
    READ_STATES {
        uuid user_id PK "no FK to identity_db"
        uuid channel_id PK "no FK to community_db"
        uuid last_read_message_id FK "NOT NULL -> messages.id"
        timestamptz updated_at "NOT NULL DEFAULT NOW()"
    }
    MESSAGES ||--o{ READ_STATES : "last-read message target"
```

Index: `idx_messages_channel_created(channel_id, created_at DESC, id DESC)`.

- `messages.id` generated by application (`Uuid::new_v4()`); `created_at` set by `Utc::now()`, enabling `(created_at, id)` ordering.
- Soft-deleted messages excluded from history and unread counts. `last_read_message_id` may reference a deleted message (FK permits it); `update_read_state` rejects a deleted target by checking `get_message`, which filters `deleted_at IS NULL`.
- Composite primary key `(user_id, channel_id)` and FK to `messages.id` without `ON DELETE`; messages are not physically deleted.
- Monotonic read-state upsert replaces target only if `(new.created_at, new.id) > (current.created_at, current.id)`.

## 5. Redis

No schema migrations; volatile state and event bus.

| Usage | Key / topic | Value | TTL / policy |
|---|---|---|---|
| Login rate limiting | `auth:login_attempts:{email}` | Integer counter (`INCR`) | `EXPIRE` = `LOGIN_WINDOW_SECS` (default 300 s) at first failure; deleted after success |
| User presence | `presence:{user_id}` | JSON `{"status":"ONLINE\|IDLE\|DND\|OFFLINE","updated_at":"<RFC3339>"}` | `EX` 45 s for Online/Idle/DND; `DEL` for Offline |
| Channel events | Pub/Sub `channel:{channel_id}` | JSON `{"event": <RealtimeEvent>}` | Ephemeral publication, `psubscribe("channel:*")` on every community instance |

- Offline is never stored: missing key implies Offline; `get_presence` returns `{status: "OFFLINE", updated_at: now}`.
- WS heartbeat uses `EXPIRE 45` for existing key, otherwise creates Online with 45 s TTL.
- Keys lack environment/instance prefixes; one shared Redis stack assumed.

## 6. Interservice Relations (No Cross-database FKs)

| Reference | Source | Target | Verification |
|---|---|---|---|
| `community_members.user_id`, `communities.owner_id` | `community_db` | `identity_db.users.id` | No auth→community verification on creation; UUID from validated JWT |
| `channels.community_id` | `community_db` | `community_db.communities.id` | Local FK + `deleted_at` check |
| `messages.channel_id`, `read_states.channel_id` | `messaging_db` | `community_db.channels.id` | Internal HTTP permissions GET before each operation |
| `messages.author_id`, `read_states.user_id` | `messaging_db` | `identity_db.users.id` | UUID from JWT, no direct identity DB check |
| `read_states.last_read_message_id` | `messaging_db` | `messaging_db.messages.id` | Local FK; service checks channel and existence |

## 7. PostgreSQL Initialization

Single script `infrastructure/postgres/init/01-create-databases.sh`, mounted at `/docker-entrypoint-initdb.d` and executed **only on first startup** of an empty `postgres_data` volume.

For each database/role/password:
1. Create LOGIN role if absent.
2. Create database owned by role if absent.
3. In database: `CREATE EXTENSION IF NOT EXISTS "pgcrypto"`, `REVOKE ALL ON SCHEMA public FROM PUBLIC`, `GRANT ALL ON SCHEMA public TO <role>`.

Operational note: credentials are interpolated into shell SQL; use passwords without SQL special characters or adapt script for production. Changing `.env` passwords after volume creation does not update PostgreSQL.
