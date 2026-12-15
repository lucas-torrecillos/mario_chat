use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PresenceStatus {
    Online,
    Idle,
    Dnd,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenceUpdate {
    pub user_id: Uuid,
    pub status: PresenceStatus,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingIndicator {
    pub channel_id: Uuid,
    pub user_id: Uuid,
    pub started_at: DateTime<Utc>,
}

//Message creation event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageCreated {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub author_id: Uuid,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

//Message deletion event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageDeleted {
    pub message_id: Uuid,
    pub channel_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum RealtimeEvent {
    PresenceUpdate(PresenceUpdate),
    TypingStart(TypingIndicator),
    MessageCreate(MessageCreated),
    MessageDelete(MessageDeleted),
}

#[cfg(feature = "grpc")]
pub mod proto {
    pub mod realtime {
        pub mod v1 {
            tonic::include_proto!("realtime.v1");
        }
    }
}
