use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::Router;
use uuid::Uuid;

use crate::dto::{
    CommunityResponse, CreateCommunityRequest, DirectoryQuery, PaginatedCommunitiesResponse,
    UpdateCommunityRequest,
};
use crate::error::AppError;
use crate::middleware::auth::AuthUser;
use crate::service::community_service;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/communities", post(create_community).get(list_directory))
        .route("/communities/me", get(list_my_communities))
        .route("/communities/mine", get(list_my_communities))
        .route(
            "/communities/{id}",
            get(get_community)
                .patch(update_community)
                .delete(delete_community),
        )
}
async fn create_community(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCommunityRequest>,
) -> Result<(StatusCode, Json<CommunityResponse>), AppError> {
    let created = community_service::create(&state.pool, auth.user_id, payload).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn list_directory(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(query): Query<DirectoryQuery>,
) -> Result<Json<PaginatedCommunitiesResponse>, AppError> {
    let page = community_service::list_public_directory(&state.pool, query).await?;
    Ok(Json(page))
}

async fn get_community(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<CommunityResponse>, AppError> {
    let community = community_service::get_by_id(&state.pool, id, auth.user_id).await?;
    Ok(Json(community))
}


async fn update_community(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateCommunityRequest>,
) -> Result<Json<CommunityResponse>, AppError> {
    let updated = community_service::update(&state.pool, id, auth.user_id, payload).await?;
    Ok(Json(updated))
}

async fn delete_community(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    community_service::delete(&state.pool, id, auth.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_my_communities(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CommunityResponse>>, AppError> {
    let items = community_service::list_user_communities(&state.pool, auth.user_id).await?;
    Ok(Json(items))
}


