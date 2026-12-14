pub mod communities;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Router, routing::get};

use crate::state::AppState;

pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/ws", get(crate::ws::session::ws_handler))
        .merge(communities::routes())
        .with_state(state)
}
async fn health() -> (StatusCode, &'static str) {
    (StatusCode::OK, "Community Service is alive")
}

async fn ready(State(state): State<AppState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, "Community Service is ready"),
        Err(error) => {
            tracing::error!(error = %error, "Database readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable")
        }
    }
}
