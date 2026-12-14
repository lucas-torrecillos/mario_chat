CREATE TYPE community_role AS ENUM ('owner', 'moderator', 'member');
CREATE TYPE channel_type AS ENUM ('discussion', 'announcement');
CREATE TYPE channel_visibility AS ENUM ('standard', 'moderator_only');

CREATE TABLE communities (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(100) NOT NULL CHECK (char_length(trim(name)) BETWEEN 2 AND 100),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 1000),
    icon_key    VARCHAR(64) NOT NULL DEFAULT 'mushroom',
    is_public   BOOLEAN NOT NULL DEFAULT TRUE,
    invite_code VARCHAR(16) UNIQUE,
    owner_id    UUID NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at  TIMESTAMPTZ
);

CREATE INDEX idx_communities_public_active
    ON communities (created_at DESC, id DESC)
    WHERE is_public = TRUE AND deleted_at IS NULL;

CREATE TABLE community_members (
    community_id UUID NOT NULL REFERENCES communities(id) ON DELETE CASCADE,
    user_id      UUID NOT NULL,
    role         community_role NOT NULL DEFAULT 'member',
    joined_at    TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (community_id, user_id)
);

CREATE INDEX idx_community_members_user_id
    ON community_members (user_id, joined_at DESC);

CREATE TABLE channels (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    community_id UUID NOT NULL REFERENCES communities(id) ON DELETE CASCADE,
    name         VARCHAR(64) NOT NULL CHECK (name ~ '^[a-z0-9][a-z0-9-]{0,62}[a-z0-9]?$'),
    channel_type channel_type NOT NULL DEFAULT 'discussion',
    visibility   channel_visibility NOT NULL DEFAULT 'standard',
    position     INTEGER NOT NULL DEFAULT 0,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at   TIMESTAMPTZ
);

CREATE UNIQUE INDEX uq_channels_community_name_active
    ON channels (community_id, name)
    WHERE deleted_at IS NULL;

CREATE INDEX idx_channels_community_order
    ON channels (community_id, position ASC, created_at ASC)
    WHERE deleted_at IS NULL;
