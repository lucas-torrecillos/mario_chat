use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::Router;
use uuid::Uuid;

use crate::dto::{ChannelResponse, CreateChannelRequest, UpdateChannelRequest};
use crate::error::AppError;
use crate::middleware::auth::AuthUser;
use crate::service::channel_service;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/communities/{community_id}/channels",
            get(list_channels).post(create_channel),
        )
        .route("/channels/{id}", patch(update_channel).delete(delete_channel))
}

async fn create_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(community_id): Path<Uuid>,
    Json(payload): Json<CreateChannelRequest>,
) -> Result<(StatusCode, Json<ChannelResponse>), AppError> {
    let channel = channel_service::create(&state.pool, community_id, auth.user_id, payload).await?;
    Ok((StatusCode::CREATED, Json(channel)))
}

async fn list_channels(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(community_id): Path<Uuid>,
) -> Result<Json<Vec<ChannelResponse>>, AppError> {
    let channels =
        channel_service::list_for_community(&state.pool, community_id, auth.user_id).await?;
    Ok(Json(channels))
}

async fn update_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateChannelRequest>,
) -> Result<Json<ChannelResponse>, AppError> {
    let updated = channel_service::update(&state.pool, id, auth.user_id, payload).await?;
    Ok(Json(updated))
}

async fn delete_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    channel_service::delete(&state.pool, id, auth.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
