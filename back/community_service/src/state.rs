use redis::Client as RedisClient;
use sqlx::PgPool;

use crate::config::Config;
use crate::presence::PresenceManager;
use crate::pubsub::PubSubBus;
use crate::ws::ConnectionHub;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    pub redis: RedisClient,
    pub hub: ConnectionHub,
    pub presence: PresenceManager,
    pub pubsub: PubSubBus,
}

impl AppState {
    pub fn new(
        pool: PgPool,
        config: Config,
        redis: RedisClient,
        hub: ConnectionHub,
        presence: PresenceManager,
        pubsub: PubSubBus,
    ) -> Self {
        Self {
            pool,
            config,
            redis,
            hub,
            presence,
            pubsub,
        }
    }
}