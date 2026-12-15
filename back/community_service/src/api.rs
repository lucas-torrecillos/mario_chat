pub mod channels;
pub mod communities;
pub mod internal;
pub mod members;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::Router;


use axum::Json;
use serde::Serialize;
use uuid::Uuid;
use crate::error::AppError;
use crate::state::AppState;

pub fn create_router(state: AppState) -> Router {
    let internal_routes = Router::new()
        .route(
            "/internal/communities/{community_id}/members/{user_id}",
            get(internal_check_membership),
        )
        .merge(internal::routes())
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_internal_token,
        ));

    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/ws", get(crate::ws::session::ws_handler))
        .merge(communities::routes())
        .merge(members::routes())
        .merge(channels::routes())
        .merge(internal_routes)
        .with_state(state)
}

async fn health() -> (StatusCode, &'static str) {
    (StatusCode::OK, "Community Service is alive")
}

async fn ready(State(state): State<AppState>) -> (StatusCode, &'static str) {
    if let Err(error) = sqlx::query("SELECT 1").execute(&state.pool).await {
        tracing::error!(error = %error, "Database readiness check failed");
        return (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable");
    }

    match check_redis_ready(&state).await {
        Ok(()) => (StatusCode::OK, "Community Service is ready"),
        Err(error) => {
            tracing::error!(error = %error, "Redis readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "Redis unavailable")
        }
    }
}

async fn check_redis_ready(state: &AppState) -> Result<(), String> {
    let mut conn = state
        .redis
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| e.to_string())?;

    let pong: String = redis::cmd("PING")
        .query_async(&mut conn)
        .await
        .map_err(|e| e.to_string())?;

    if pong.eq_ignore_ascii_case("PONG") {
        Ok(())
    } else {
        Err(format!("Unexpected PING response: {pong}"))
    }
}

pub async fn require_internal_token(
    State(_state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let expected_token = std::env::var("INTERNAL_SERVICE_TOKEN").unwrap_or_default();
    if expected_token.is_empty() {
        return Err(AppError::Unauthorized(
            "Internal service token not configured".to_string(),
        ));
    }

    let provided_token = req
        .headers()
        .get("x-internal-token")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("Missing X-Internal-Token header".to_string()))?;

    if !crate::grpc::constant_time_eq(provided_token.as_bytes(), expected_token.as_bytes()) {
        return Err(AppError::Unauthorized(
            "Invalid X-Internal-Token header".to_string(),
        ));
    }

    Ok(next.run(req).await)
}
#[derive(Serialize)]
struct InternalMembershipResponse {
    is_member: bool,
    role: Option<crate::model::CommunityRole>,
}

async fn internal_check_membership(
    State(state): State<AppState>,
    Path((community_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<InternalMembershipResponse>, AppError> {
    let role: Option<crate::model::CommunityRole> = sqlx::query_scalar(
        r#"
        SELECT cm.role
        FROM community_members cm
        INNER JOIN communities c ON c.id = cm.community_id
        WHERE cm.community_id = $1
          AND cm.user_id = $2
          AND c.deleted_at IS NULL
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;

    Ok(Json(InternalMembershipResponse {
        is_member: role.is_some(),
        role,
    }))
}