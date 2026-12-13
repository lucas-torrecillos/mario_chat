CREATE TABLE messages
(
    id         UUID PRIMARY KEY,--UUID of the message
    channel_id UUID        NOT NULL,--Outside ket for the channel the message is sent to
    author_id  UUID        NOT NULL,--Outside key for the user that sent the message
    content    TEXT        NOT NULL,--Text/Content of the message
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),--Time the message is sent
    deleted_at TIMESTAMPTZ--Time the message is deleted (if deleted)
);

--Optimisation to search messages from a channel to make API searches faster
CREATE INDEX idx_messages_channel_created
    ON messages (channel_id, created_at DESC, id DESC);