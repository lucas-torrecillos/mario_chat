use sqlx::PgPool;
use tracing::error;
use uuid::Uuid;

use crate::model::{Message, ReadState};
use crate::repository;

const MAX_MESSAGE_LENGTH: usize = 2000;
const MAX_HISTORY_LIMIT: i64 = 100;

//Create and add a new message to the database
pub async fn create_message(
    pool: &PgPool,
    channel_id: Uuid,
    author_id: Uuid,
    content: &str,
) -> Result<Message, String> {
    //Message must have a non-empty content (and not juste spaces)
    if content.trim().is_empty() {
        return Err("Message cannot be empty".to_string());
    }
    //Message must be under the max lenght
    if content.chars().count() > MAX_MESSAGE_LENGTH {
        return Err("Message is too long".to_string());
    }
    //If checks passes we create the message
    match repository::create_message(pool, channel_id, author_id, content).await {
        Ok(message) => Ok(message),
        Err(error) => {
            error!(%channel_id,%author_id,%error,"Failed to create message");
            Err("Failed to create message".to_string())
        }
    }
}

//Get message by ID
pub async fn get_message(pool: &PgPool, message_id: Uuid) -> Result<Option<Message>, sqlx::Error> {
    repository::get_message(pool, message_id).await
}

//Get the lasts <limit> messages from a channel
pub async fn get_messages(
    pool: &PgPool,
    channel_id: Uuid,
    limit: i64,
    before: Option<Uuid>, //
) -> Result<Vec<Message>, String> {
    //Checks if the request doesn't ask for too much messages at once
    if limit <= 0 || limit > MAX_HISTORY_LIMIT {
        return Err("Invalid history limit".to_string());
    }
    match repository::get_messages(pool, channel_id, limit, before).await {
        Ok(messages) => Ok(messages),
        Err(error) => {
            error!(%channel_id,%error,"Failed to retrieve messages");
            Err("Failed to retrieve messages".to_string())
        }
    }
}

//Soft delete a message
pub async fn delete_message(
    pool: &PgPool,
    channel_id: Uuid,
    message_id: Uuid,
    user_id: Uuid,
    can_moderate: bool,
) -> Result<bool, sqlx::Error> {
    repository::delete_message(pool, channel_id, message_id, user_id, can_moderate).await
}

//Get read state by user id and channel id
pub async fn get_read_state(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
) -> Result<Option<ReadState>, sqlx::Error> {
    repository::get_read_state(pool, user_id, channel_id).await
}

//Create/Update read state of a user in a channel
pub async fn update_read_state(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
) -> Result<ReadState, String> {
    match repository::get_message(pool, message_id).await {
        Ok(Some(message)) => {
            if message.channel_id != channel_id {
                return Err("Message does not belong to this channel".to_string());
            }
        }
        Ok(None) => {
            return Err("Message not found".to_string());
        }
        Err(error) => {
            error!(%channel_id,%user_id,%message_id,%error,"Failed to retrieve message");
            return Err("Failed to update read state".to_string());
        }
    }
    match repository::update_read_state(pool, user_id, channel_id, message_id).await {
        Ok(Some(read_state)) => Ok(read_state),
        Ok(None) => match repository::get_read_state(pool, user_id, channel_id).await {
            Ok(Some(read_state)) => Ok(read_state),
            Ok(None) => Err("Failed to update read state".to_string()),
            Err(error) => {
                error!(%channel_id,%user_id,%message_id,%error,"Failed to retrieve read state");
                Err("Failed to retrieve read state".to_string())
            }
        },
        Err(error) => {
            error!(%channel_id,%user_id,%message_id,%error,"Failed to update read state");
            Err("Failed to update read state".to_string())
        }
    }
}

//Counts unread messages in a channel for a user
pub async fn get_unread_count(
    pool: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
) -> Result<i64, sqlx::Error> {
    repository::get_unread_count(pool, user_id, channel_id).await
}
