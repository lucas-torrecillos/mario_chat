use crate::model::Message;
use crate::service;
use crate::state::AppState;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;
use uuid::Uuid;

//Request structures
#[derive(Deserialize)]
struct CreateMessageRequest {
    content: String,
}

#[derive(Deserialize)]
struct GetMessagesQuery {
    limit: Option<i64>,
}

//The Router will all endpoints for the service
pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route(
            "/channels/{channel_id}/messages",
            get(get_messages).post(create_message),
        )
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

//Create a message
async fn create_message(
    State(state): State<AppState>,
    Path(channel_id): Path<Uuid>,
    Json(request): Json<CreateMessageRequest>,
) -> Result<(StatusCode, Json<Message>), (StatusCode, String)> {
    let author_id = Uuid::from_u128(1); //Temporary author ID for testing
    match service::create_message(&state.pool, channel_id, author_id, &request.content).await {
        Ok(message) => Ok((StatusCode::CREATED, Json(message))),
        Err(error) => {
            let status = match error.as_str() {
                "Message cannot be empty" => StatusCode::BAD_REQUEST,
                "Message is too long" => StatusCode::BAD_REQUEST,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            Err((status, error))
        }
    }
}

//Retrieve channel history
async fn get_messages(
    State(state): State<AppState>,
    Path(channel_id): Path<Uuid>,
    Query(query): Query<GetMessagesQuery>,
) -> Result<Json<Vec<Message>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or_else(|| 50); //If there are no limits told we init it at 50 by default

    match service::get_messages(&state.pool, channel_id, limit).await {
        Ok(messages) => Ok(Json(messages)),
        Err(error) => {
            let status = match error.as_str() {
                "Invalid history limit" => StatusCode::BAD_REQUEST, //If it's out the size allowed for the request
                _ => StatusCode::INTERNAL_SERVER_ERROR, //If it's just not working (all other errors)
            };
            Err((status, error))
        }
    }
}