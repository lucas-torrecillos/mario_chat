use crate::model::{Message, ReadState};
use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

//Create and add a new message to the database
pub async fn create_message(
    pool: &PgPool,
    channel_id: Uuid,
    author_id: Uuid,
    content: &str,
) -> Result<Message, sqlx::Error> {
    sqlx::query_as::<_, Message>(
        "INSERT INTO messages (id, channel_id, author_id, content, created_at) VALUES ($1, $2, $3, $4, $5) RETURNING *",
    )
    .bind(Uuid::new_v4()).bind(channel_id).bind(author_id).bind(content).bind(Utc::now())//For safety
    .fetch_one(pool).await
}

//Get message by ID
pub async fn get_message(pool: &PgPool, message_id: Uuid) -> Result<Option<Message>, sqlx::Error> {
    sqlx::query_as::<_, Message>("SELECT * FROM messages WHERE id = $1 AND deleted_at IS NULL")
        .bind(message_id) //For safety
        .fetch_optional(pool)
        .await
}

//Get the lasts <limit> messages from a channel with cursor-based pagination
pub async fn get_messages(
    pool: &PgPool,
    channel_id: Uuid,
    limit: i64,
    before: Option<Uuid>,
) -> Result<Vec<Message>, sqlx::Error> {
    sqlx::query_as::<_, Message>(
        "SELECT *
         FROM messages
         WHERE channel_id = $1
         AND deleted_at IS NULL
         AND (
             $3::UUID IS NULL
             OR (created_at, id) < (
                 SELECT created_at, id
                 FROM messages
                 WHERE id = $3
                 AND channel_id = $1
             )
         )
         ORDER BY created_at DESC, id DESC
         LIMIT $2",
    )
    .bind(channel_id)
    .bind(limit)
    .bind(before) //For safety
    .fetch_all(pool)
    .await
}

//Deletion of a message (soft delete so we keep it in the dadabase)
pub async fn delete_message(
    pool: &PgPool,
    channel_id: Uuid,
    message_id: Uuid,
    user_id: Uuid,
    can_moderate: bool,
) -> Result<bool, sqlx::Error> {
    let result = match sqlx::query(
        "UPDATE messages
     SET deleted_at = NOW()
     WHERE id = $1
     AND channel_id = $2
     AND (author_id = $3 OR $4::BOOLEAN)
     AND deleted_at IS NULL",
    )
    .bind(message_id).bind(channel_id).bind(user_id).bind(can_moderate)//For safety
    .execute(pool)
    .await
    {
        Ok(result) => result,
        Err(error) => return Err(error), //Return the error to Result
    };
    Ok(result.rows_affected() > 0)
}

//Get read state by user id and channel id
pub async fn get_read_state(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
) -> Result<Option<ReadState>, sqlx::Error> {
    sqlx::query_as::<_, ReadState>(
        "SELECT *
         FROM read_states
         WHERE user_id = $1
         AND channel_id = $2",
    )
    .bind(user_id)
    .bind(channel_id) //For safety
    .fetch_optional(pool) //For when the user never opened the channel yet
    .await
}

//Create/Updates the read state of a user
pub async fn update_read_state(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
) -> Result<Option<ReadState>, sqlx::Error> {
    sqlx::query_as::<_, ReadState>(
        "
        --Creates the read state only if the message exists and is from the channel
        INSERT INTO read_states (
            user_id,
            channel_id,
            last_read_message_id
         )
        SELECT $1, $2, id
        FROM messages
        WHERE id = $3
        AND channel_id = $2
        --If the states already exists, updates it (a soft deleted message can still be used as a read state)
        ON CONFLICT (user_id, channel_id)
        DO UPDATE SET
            last_read_message_id = EXCLUDED.last_read_message_id,--
            updated_at = NOW()
        --To make sure we don't go backwards on the reading of the messages on an update
        WHERE EXISTS (
           SELECT 1
           FROM messages AS current_message
           JOIN messages AS incoming_message
               ON incoming_message.id = EXCLUDED.last_read_message_id
           WHERE current_message.id = read_states.last_read_message_id
           AND (incoming_message.created_at, incoming_message.id)
               > (current_message.created_at, current_message.id)
        )
         RETURNING *",
    )
    .bind(user_id)
    .bind(channel_id)
    .bind(message_id) //For safety
    .fetch_optional(pool)
    .await
}

//Count unread messages for a user in a channel
pub async fn get_unread_count(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)
         FROM messages AS m
         WHERE m.channel_id = $1
         AND m.deleted_at IS NULL
         AND (
             NOT EXISTS (
                 SELECT 1
                 FROM read_states
                 WHERE user_id = $2
                 AND channel_id = $1
             )
             OR (m.created_at, m.id) > (
                 SELECT lm.created_at, lm.id
                 FROM read_states AS rs
                 JOIN messages AS lm
                     ON lm.id = rs.last_read_message_id
                 WHERE rs.user_id = $2
                 AND rs.channel_id = $1
             )--Nightmare fuel
         )",
    )
    .bind(channel_id)
    .bind(user_id) //For safety
    .fetch_one(pool)
    .await
}
