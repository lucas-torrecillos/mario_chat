use std::sync::Arc;
use redis::Client as RedisClient;
use shared_auth::JwtValidator;
use sqlx::PgPool;
use shared_auth::JwtValidator;
use std::sync::Arc;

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
    pub jwt_validator: Option<Arc<JwtValidator>>,
}

impl AppState {
    pub fn new(
        pool: PgPool,
        config: Config,
        redis: RedisClient,
        hub: ConnectionHub,
        presence: PresenceManager,
        pubsub: PubSubBus,
        jwt_validator: Option<JwtValidator>,
    ) -> Self {
        Self {
            pool,
            config,
            redis,
            hub,
            presence,
            pubsub,
            jwt_validator: jwt_validator.map(Arc::new),
        }
    }
}