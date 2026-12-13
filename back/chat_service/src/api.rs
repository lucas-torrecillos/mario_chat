use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::{Router, routing::get};

//The Router will all endpoints for the service
pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .with_state(state)
}

//Function to check if the microservice is running (for testing)
async fn health(State(state): State<AppState>) -> (StatusCode, &'static str) {
    //Checks if the PostgreSQL database answers (like a ping)
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, "Chat Service is running"), //Like code 200 if all good
        Err(error) => {
            eprintln!("Database health check failed: {error}");
            (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable") //Like code 503 if it can't get an answer from the database
        }
    }
}
