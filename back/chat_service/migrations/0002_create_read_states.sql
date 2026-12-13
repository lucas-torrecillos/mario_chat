CREATE TABLE read_states
(
    user_id              UUID        NOT NULL,
    channel_id           UUID        NOT NULL,
    last_read_message_id UUID        NOT NULL,
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    PRIMARY KEY (user_id, channel_id),

    FOREIGN KEY (last_read_message_id)
        REFERENCES messages (id)
);