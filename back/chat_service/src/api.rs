use crate::model::{Message, ReadState};
use crate::service;
use crate::state::AppState;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get},
};
use serde::{Deserialize, Serialize};
use tracing::error;
use uuid::Uuid;
use crate::auth::AuthenticatedUser;
use crate::community;
use crate::realtime;
use shared_contracts::{RealtimeEvent, MessageCreated, MessageDeleted};
use tracing::warn;

//Request structures
#[derive(Deserialize)]
struct CreateMessageRequest {
    content: String,
}

#[derive(Deserialize)]
pub struct GetMessagesQuery {
    pub limit: Option<i64>,
    pub before: Option<Uuid>,
}
//For read state
#[derive(Deserialize)]
pub struct UpdateReadStateRequest {
    pub message_id: Uuid,
}
//For counting unread messages
#[derive(Serialize)]
pub struct UnreadCountResponse {
    pub unread_count: i64,
}

//The Router will all endpoints for the service
pub fn create_router(state: AppState) -> Router {
    Router::new()
        //Get the health of the service
        .route("/health", get(health))
        //To interact with messages
        .route(
            "/channels/{channel_id}/messages",
            get(get_messages).post(create_message),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}",
            delete(delete_message),
        )
        //To interact with the read state of a channel (with connected user)
        .route(
            "/channels/{channel_id}/read-state",
            get(get_read_state).put(update_read_state),
        )
        //Count of unread messages for a user in a channel
        .route("/channels/{channel_id}/unread-count", get(get_unread_count))
        .with_state(state)
}

//Function to check if the microservice is running (for testing)
async fn health(State(state): State<AppState>) -> (StatusCode, &'static str) {
    //Checks if the PostgreSQL database answers (like a ping)
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, "Chat Service is running"), //Like code 200 if all good
        Err(error) => {
            error!("Database health check failed: {error}");
            (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable") //Like code 503 if it can't get an answer from the database
        }
    }
}

//Create a message
async fn create_message(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
    Json(request): Json<CreateMessageRequest>,
) -> Result<(StatusCode, Json<Message>), (StatusCode, String)> {
    require_post_permission(&state, channel_id, user.user_id).await?;
    let author_id = user.user_id; //Importing ID from auth
    match service::create_message(&state.pool, channel_id, author_id, &request.content).await {
        Ok(message) => {
            //Create the realtime event
            let event = RealtimeEvent::MessageCreate(MessageCreated {
                id: message.id,
                channel_id: message.channel_id,
                author_id: message.author_id,
                content: message.content.clone(),
                created_at: message.created_at,
            });
            //Publish the event
            if let Err(error) = realtime::publish_event(&state, channel_id, "MESSAGE_CREATE", event).await {
                warn!(%channel_id,%error,"Failed to publish message creation event");
            }
            Ok((StatusCode::CREATED, Json(message)))
        }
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
    user: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
    Query(query): Query<GetMessagesQuery>,
) -> Result<Json<Vec<Message>>, (StatusCode, String)> {
    require_read_permission(&state, channel_id, user.user_id).await?;
    let limit = query.limit.unwrap_or(50);
    match service::get_messages(&state.pool, channel_id, limit, query.before).await {
        Ok(messages) => Ok(Json(messages)),
        Err(error) => {
            let status = match error.as_str() {
                "Invalid history limit" => StatusCode::BAD_REQUEST,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            Err((status, error))
        }
    }
}

//Soft delete a message
async fn delete_message(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((channel_id, message_id)): Path<(Uuid, Uuid)>,
) -> (StatusCode, &'static str) {
    //Retrieve channel permissions
    let permissions = match community::check_permissions(&state, channel_id, user.user_id).await {
        Ok(permissions) => permissions,
        Err(error) => return error,
    };
    //Verify channel access
    if !permissions.can_read {
        return (StatusCode::FORBIDDEN, "You cannot access this channel");
    }
    match service::delete_message(&state.pool, channel_id, message_id, user.user_id, permissions.can_moderate_messages).await {
        Ok(true) => {
            //Create the realtime event
            let event = RealtimeEvent::MessageDelete(MessageDeleted {
                message_id,
                channel_id,
            });
            //Publish the event
            if let Err(error) = realtime::publish_event(&state, channel_id, "MESSAGE_DELETE", event).await {
                warn!(%channel_id,%message_id,%error,"Failed to publish message deletion event");
            }
            (StatusCode::NO_CONTENT, "")
        }
        Ok(false) => (StatusCode::NOT_FOUND, "Message not found"),
        Err(error) => {
            error!(%channel_id,%message_id,%error,"Failed to delete message");
            (StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete message")
        }
    }
}

//Get read state by user id and channel id
async fn get_read_state(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
) -> Result<Json<Option<ReadState>>, (StatusCode, String)> {
    require_read_permission(&state, channel_id, user.user_id).await?;
    let user_id = user.user_id; //Importing ID from auth
    match service::get_read_state(&state.pool, user_id, channel_id).await {
        Ok(read_state) => Ok(Json(read_state)),
        Err(error) => {
            error!(%channel_id,%error,"Failed to retrieve read state");
            Err((StatusCode::INTERNAL_SERVER_ERROR, "Failed to retrieve read state".to_string()))
        }
    }
}

//Get read state by user id and channel id
async fn update_read_state(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
    Json(request): Json<UpdateReadStateRequest>,
) -> Result<Json<ReadState>, (StatusCode, String)> {
    require_read_permission(&state, channel_id, user.user_id).await?;
    let user_id = user.user_id; //Importing ID from auth
    match service::update_read_state(&state.pool, user_id, channel_id, request.message_id).await {
        Ok(read_state) => Ok(Json(read_state)),
        Err(error) => {
            let status = match error.as_str() {
                "Message not found" => StatusCode::NOT_FOUND,
                "Message does not belong to this channel" => StatusCode::BAD_REQUEST,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            Err((status, error))
        }
    }
}

//Counts unread messages
async fn get_unread_count(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
) -> Result<Json<UnreadCountResponse>, (StatusCode, String)> {
    require_read_permission(&state, channel_id, user.user_id).await?;
    let user_id = user.user_id; //Importing ID from auth
    match service::get_unread_count(&state.pool, user_id, channel_id).await {
        Ok(unread_count) => Ok(Json(UnreadCountResponse { unread_count })),
        Err(error) => {
            error!(%channel_id,%error,"Failed to retrieve unread count");
            Err((StatusCode::INTERNAL_SERVER_ERROR, "Failed to retrieve unread count".to_string()))
        }
    }
}

//Verify that the authenticated user can access the channel
async fn require_read_permission(
    state: &AppState,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    let permissions = community::check_permissions(state, channel_id, user_id).await
        .map_err(|(status, message)| (status, message.to_string()))?;
    if !permissions.can_read {
        return Err((StatusCode::FORBIDDEN, "You cannot access this channel".to_string(),));
    }
    Ok(())
}

//Verify that the authenticated user can post messages
async fn require_post_permission(
    state: &AppState,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    let permissions = community::check_permissions(state, channel_id, user_id).await
        .map_err(|(status, message)| (status, message.to_string()))?;
    if !permissions.can_post {
        return Err((StatusCode::FORBIDDEN, "You cannot post messages in this channel".to_string(),));
    }
    Ok(())
}