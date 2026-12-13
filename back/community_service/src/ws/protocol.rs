use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_contracts::{PresenceStatus, RealtimeEvent};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(tag = "op", content = "d")]
pub enum ClientMessage {
    #[serde(rename = "IDENTIFY")]
    Identify { token: String },

    #[serde(rename = "HEARTBEAT")]
    Heartbeat,

    #[serde(rename = "SUBSCRIBE")]
    Subscribe { channel_id: Uuid },

    #[serde(rename = "UNSUBSCRIBE")]
    Unsubscribe { channel_id: Uuid },

    #[serde(rename = "PRESENCE_UPDATE")]
    PresenceUpdate { status: PresenceStatus },

    #[serde(rename = "TYPING_START")]
    TypingStart { channel_id: Uuid },
}

#[derive(Debug,Clone, Serialize)]
#[serde(tag = "op", content = "d")]
pub enum ServerMessage {
    #[serde(rename = "HELLO")]
    Hello { heartbeat_interval_ms: u64 },

    #[serde(rename = "HEARTBEAT_ACK")]
    HeartbeatAck,

    #[serde(rename = "READY")]
    Ready { user_id: Uuid },

    #[serde(rename = "DISPATCH")]
    Dispatch {
        event: RealtimeEvent,
        #[serde(skip_serializing_if = "Option::is_none")]
        extra: Option<Value>,
    },

    #[serde(rename = "ERROR")]
    Error { message: String },
}