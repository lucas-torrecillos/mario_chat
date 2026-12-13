use crate::model::Message;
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
    .bind(before)//For safety
    .fetch_all(pool)
    .await
}

//Deletion of a message (soft delete so we keep it in the dadabase)
pub async fn delete_message(
    pool: &PgPool,
    channel_id: Uuid,
    message_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = match sqlx::query(
        "UPDATE messages
     SET deleted_at = NOW()
     WHERE id = $1
     AND channel_id = $2
     AND deleted_at IS NULL",
    )
    .bind(message_id)
    .bind(channel_id) //For safety
    .execute(pool)
    .await
    {
        Ok(result) => result,
        Err(error) => return Err(error), //Return the error to Result
    };
    Ok(result.rows_affected() > 0)
}
