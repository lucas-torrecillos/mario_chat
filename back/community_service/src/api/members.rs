use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, patch, post};
use uuid::Uuid;

use crate::dto::{InviteCodeResponse, MemberResponse, UpdateMemberRoleRequest};
use crate::error::AppError;
use crate::middleware::auth::AuthUser;
use crate::service::member_service;
use crate::state::AppState;
use shared_contracts::PresenceUpdate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/communities/{id}/join", post(join_public))
        .route("/invites/{code}/join", post(join_by_invite))
        .route("/communities/{id}/leave", delete(leave_community))
        .route(
            "/communities/{id}/invite/regenerate",
            post(regenerate_invite),
        )
        .route("/communities/{id}/members", get(list_members))
        .route(
            "/communities/{id}/members/{user_id}/role",
            patch(update_member_role),
        )
        .route("/communities/{id}/members/{user_id}", delete(kick_member))
        .route("/communities/{id}/presences", get(list_presences))
}

async fn join_public(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<MemberResponse>), AppError> {
    let member = member_service::join_public(&state.pool, id, auth.user_id).await?;
    Ok((StatusCode::CREATED, Json(member)))
}

async fn join_by_invite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(code): Path<String>,
) -> Result<(StatusCode, Json<MemberResponse>), AppError> {
    let member = member_service::join_by_invite(&state.pool, &code, auth.user_id).await?;
    Ok((StatusCode::CREATED, Json(member)))
}

async fn leave_community(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    member_service::leave(&state.pool, id, auth.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn regenerate_invite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<InviteCodeResponse>, AppError> {
    let res = member_service::regenerate_invite(&state.pool, id, auth.user_id).await?;
    Ok(Json(res))
}

async fn list_members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<MemberResponse>>, AppError> {
    let members = member_service::list_members(&state.pool, id, auth.user_id).await?;
    Ok(Json(members))
}

async fn update_member_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, user_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateMemberRoleRequest>,
) -> Result<Json<MemberResponse>, AppError> {
    let updated =
        member_service::update_role(&state.pool, id, user_id, auth.user_id, payload.role).await?;
    Ok(Json(updated))
}

async fn kick_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    member_service::kick_member(&state.pool, id, user_id, auth.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

//Retrieve the presence of community members
async fn list_presences(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<PresenceUpdate>>, AppError> {
    let members = member_service::list_members(
        &state.pool,
        id,
        auth.user_id
    ).await?;
    let mut presences = Vec::with_capacity(members.len());
    for member in members {
        let presence = state.presence
            .get_presence(member.user_id)
            .await
            .map_err(|error| AppError::Internal(error.to_string()))?;
        presences.push(presence);
    }
    Ok(Json(presences))
}
