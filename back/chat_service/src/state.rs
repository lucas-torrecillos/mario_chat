use sqlx::PgPool;

#[derive(Clone)] //To use the same state between handlers
pub struct AppState {
    pub pool: PgPool,
}