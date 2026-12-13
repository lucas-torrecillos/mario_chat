use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;


#[derive(Debug, Serialize, FromRow)]
pub struct Message {
    pub id: Uuid,
    pub channel_id: Uuid,//Channel the messages is in
    pub author_id: Uuid,//User that wrote the message
    pub content: String,//Content/text of the message
    pub created_at: DateTime<Utc>,//Date of creation of the message
    pub deleted_at: Option<DateTime<Utc>>,//Date of deletion of the message
}