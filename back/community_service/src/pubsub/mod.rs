use redis::{aio::MultiplexedConnection, AsyncCommands, Client};
use serde::{Deserialize, Serialize};
use shared_contracts::RealtimeEvent;
use tokio_stream::StreamExt;
use uuid::Uuid;

use crate::ws::{protocol::ServerMessage, ConnectionHub};

#[derive(Debug, Serialize, Deserialize)]
struct PubSubPayload {
    event: RealtimeEvent,
}

#[derive(Clone)]
pub struct PubSubBus {
    conn: MultiplexedConnection,
}

impl PubSubBus {
    pub async fn new(redis_url: &str) -> Result<Self, redis::RedisError> {
        let client = Client::open(redis_url)?;
        let conn = client.get_multiplexed_async_connection().await?;
        Ok(Self { conn })
    }

    pub fn channel_topic(channel_id: Uuid) -> String {
        format!("channel:{channel_id}")
    }

    pub async fn publish_channel_event(
        &self,
        channel_id: Uuid,
        event: RealtimeEvent,
    ) -> Result<(), redis::RedisError> {
        let mut conn = self.conn.clone();
        let topic = Self::channel_topic(channel_id);
        let serialized = serde_json::to_string(&PubSubPayload { event }).unwrap_or_default();
        let _: () = conn.publish(topic, serialized).await?;
        Ok(())
    }
}

pub async fn run_pubsub_listener(redis_url: String, hub: ConnectionHub) {
    let client = match Client::open(redis_url.as_str()) {
        Ok(c) => c,
        Err(err) => {
            tracing::error!(?err, "Impossible d'ouvrir le client Redis Pub/Sub");
            return;
        }
    };

    let mut pubsub = match client.get_async_pubsub().await {
        Ok(ps) => ps,
        Err(err) => {
            tracing::error!(?err, "Impossible de créer la connexion Pub/Sub asynchrone");
            return;
        }
    };

    if let Err(err) = pubsub.psubscribe("channel:*").await {
        tracing::error!(?err, "Échec du psubscribe sur channel:*");
        return;
    }

    tracing::info!("Abonné aux canaux Redis Pub/Sub channel:*");

    let mut stream = pubsub.into_on_message();
    while let Some(msg) = stream.next().await {
        let channel_name: String = match msg.get_channel_name().parse() {
            Ok(name) => name,
            Err(_) => continue,
        };

        let Some(id_str) = channel_name.strip_prefix("channel:") else {
            continue;
        };
        let Ok(channel_id) = Uuid::parse_str(id_str) else {
            continue;
        };

        let payload_str: String = match msg.get_payload() {
            Ok(p) => p,
            Err(_) => continue,
        };

        let Ok(parsed) = serde_json::from_str::<PubSubPayload>(&payload_str) else {
            tracing::warn!(%channel_id, "Payload Pub/Sub invalide ignoré");
            continue;
        };

        hub.broadcast_to_channel(
            channel_id,
            ServerMessage::Dispatch {
                event: parsed.event,
                extra: None,
            },
        )
        .await;
    }
}