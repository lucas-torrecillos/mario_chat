use sqlx::PgPool;
use shared_auth::JwtValidator;
use std::sync::Arc;//Atomically Reference Counted for multiple tasks to own a same object safely

#[derive(Clone)]
pub struct AppState {//To use the same state between handlers
    pub pool: PgPool,
    pub jwt_validator: Arc<JwtValidator>,
}