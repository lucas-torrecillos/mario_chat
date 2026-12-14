use std::sync::Arc;

use redis::Client as RedisClient;
use sqlx::PgPool;

use crate::config::AppConfig;
use crate::repository::AuthRepository;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub repo: AuthRepository,
    pub redis: RedisClient,
}

impl AppState {
    pub fn new(config: AppConfig, pool: PgPool, redis: RedisClient) -> Self {
        Self {
            config: Arc::new(config),
            repo: AuthRepository::new(pool),
            redis,
        }
    }
}
