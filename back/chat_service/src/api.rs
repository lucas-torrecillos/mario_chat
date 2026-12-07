use axum::{Router, routing::get};

//The Router will all endpoints for the service
pub fn create_router() -> Router {
    Router::new().route("/health", get(health))
}

//Function to check if the microservice is running (for testing)
async fn health() -> &'static str {
    "Chat Service is running"
}
