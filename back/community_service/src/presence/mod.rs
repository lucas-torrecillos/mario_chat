use chrono::{DateTime, Utc};
use redis::{aio::MultiplexedConnection, AsyncCommands, Client};
use serde::{Deserialize, Serialize};
use shared_contracts::{PresenceStatus, PresenceUpdate};
use uuid::Uuid;

const PRESENCE_TTL_SECS: u64 = 45;

#[derive(Debug, Serialize, Deserialize)]
struct StoredPresence {
    status: PresenceStatus,
    updated_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct PresenceManager {
    conn: MultiplexedConnection,
}

impl PresenceManager {
    pub async fn new(redis_url: &str) -> Result<Self, redis::RedisError> {
        let client = Client::open(redis_url)?;
        let conn = client.get_multiplexed_async_connection().await?;
        Ok(Self { conn })
    }

    fn key(user_id: Uuid) -> String {
        format!("presence:{user_id}")
    }

    pub async fn set_status(
        &self,
        user_id: Uuid,
        status: PresenceStatus,
    ) -> Result<PresenceUpdate, redis::RedisError> {
        let mut conn = self.conn.clone();
        let now = Utc::now();
        let key = Self::key(user_id);

        if status == PresenceStatus::Offline {
            let _: () = conn.del(&key).await?;
        } else {
            let payload = serde_json::to_string(&StoredPresence {
                status: status.clone(),
                updated_at: now,
            })
            .unwrap_or_default();

            let _: () = conn.set_ex(&key, payload, PRESENCE_TTL_SECS).await?;
        }

        Ok(PresenceUpdate {
            user_id,
            status,
            updated_at: now,
        })
    }

    pub async fn touch_heartbeat(&self, user_id: Uuid) -> Result<(), redis::RedisError> {
        let mut conn = self.conn.clone();
        let key = Self::key(user_id);
        let exists: bool = conn.exists(&key).await?;
        if exists {
            let _: () = conn.expire(&key, PRESENCE_TTL_SECS as i64).await?;
        } else {
            let _ = self.set_status(user_id, PresenceStatus::Online).await?;
        }
        Ok(())
    }
    pub async fn get_presence(&self, user_id: Uuid) -> Result<PresenceUpdate, redis::RedisError> {
    let mut conn = self.conn.clone();
    let key = Self::key(user_id);
    let raw: Option<String> = conn.get(&key).await?;

    match raw {
        Some(json) => {
            if let Ok(stored) = serde_json::from_str::<StoredPresence>(&json) {
                return Ok(PresenceUpdate {
                    user_id,
                    status: stored.status,
                    updated_at: stored.updated_at,
                });
            }
        }
        None => {}
    }

    Ok(PresenceUpdate {
        user_id,
        status: PresenceStatus::Offline,
        updated_at: Utc::now(),
    })
}
}