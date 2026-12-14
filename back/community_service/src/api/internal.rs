use axum::Json;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::Router;
use uuid::Uuid;

use crate::dto::ChannelPermissionsResponse;
use crate::error::AppError;
use crate::service::channel_service;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/internal/channels/{channel_id}/permissions/{user_id}",
        get(check_channel_permissions),
    )
}

async fn check_channel_permissions(
    State(state): State<AppState>,
    Path((channel_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ChannelPermissionsResponse>, AppError> {
    let perms = channel_service::check_permissions(&state.pool, channel_id, user_id).await?;
    Ok(Json(perms))
}
