use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AuthError;
use crate::model::{PublicUser, UserProfile};
use crate::service::{AccessTokenClaims, AuthService, AuthTokensResponse};
use crate::state::AppState;

#[derive(Clone)]
struct ApiState {
    app: AppState,
    auth: AuthService,
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub username: String,
    pub password: String,
    pub avatar_key: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Deserialize)]
pub struct LogoutRequest {
    pub refresh_token: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateMeRequest {
    pub username: Option<String>,
    pub avatar_key: Option<String>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

pub fn build_router(state: AppState) -> Router {
    let api_state = ApiState {
        auth: AuthService::new(state.clone()),
        app: state,
    };

    Router::new()
        .route("/health", get(health))
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
        .route("/users/me", get(get_me).patch(update_me))
        .route("/users/{user_id}", get(get_user_profile))
        .with_state(api_state)
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "auth_service",
    })
}

//Retrieve a user's public profile
async fn get_user_profile(
    State(state): State<ApiState>,
    Path(user_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<UserProfile>, AuthError> {
    extract_user_id_from_bearer(&headers, &state.app)?;
    let profile = state.auth.get_profile(user_id).await?;
    Ok(Json(profile))
}

async fn register(
    State(state): State<ApiState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthTokensResponse>), AuthError> {
    let res = state
        .auth
        .register(
            &payload.email,
            &payload.username,
            &payload.password,
            payload.avatar_key.as_deref(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

async fn login(
    State(state): State<ApiState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthTokensResponse>, AuthError> {
    let res = state.auth.login(&payload.email, &payload.password).await?;
    Ok(Json(res))
}

async fn refresh(
    State(state): State<ApiState>,
    Json(payload): Json<RefreshRequest>,
) -> Result<Json<AuthTokensResponse>, AuthError> {
    let res = state.auth.refresh(&payload.refresh_token).await?;
    Ok(Json(res))
}

async fn logout(
    State(state): State<ApiState>,
    Json(payload): Json<LogoutRequest>,
) -> Result<StatusCode, AuthError> {
    if let Some(token) = payload.refresh_token {
        state.auth.logout(&token).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get_me(
    State(state): State<ApiState>,
    headers: HeaderMap,
) -> Result<Json<PublicUser>, AuthError> {
    let user_id = extract_user_id_from_bearer(&headers, &state.app)?;
    let user = state.auth.get_me(user_id).await?;
    Ok(Json(user))
}

async fn update_me(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Json(payload): Json<UpdateMeRequest>,
) -> Result<Json<PublicUser>, AuthError> {
    let user_id = extract_user_id_from_bearer(&headers, &state.app)?;
    let user = state
        .auth
        .update_me(
            user_id,
            payload.username.as_deref(),
            payload.avatar_key.as_deref(),
        )
        .await?;
    Ok(Json(user))
}

fn extract_user_id_from_bearer(headers: &HeaderMap, app: &AppState) -> Result<Uuid, AuthError> {
    let auth_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(AuthError::Unauthorized)?;

    let token = auth_header
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or(AuthError::Unauthorized)?;

    let decoding_key = DecodingKey::from_rsa_pem(app.config.jwt_public_key_pem.as_bytes())
        .or_else(|_| DecodingKey::from_ec_pem(app.config.jwt_public_key_pem.as_bytes()))
        .map_err(|_| AuthError::Internal)?;

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[&app.config.jwt_issuer]);
    validation.set_audience(&[&app.config.jwt_audience]);

    let token_data = decode::<AccessTokenClaims>(token, &decoding_key, &validation)
        .or_else(|_| {
            let mut ec_val = Validation::new(Algorithm::ES256);
            ec_val.set_issuer(&[&app.config.jwt_issuer]);
            ec_val.set_audience(&[&app.config.jwt_audience]);
            decode::<AccessTokenClaims>(token, &decoding_key, &ec_val)
        })
        .map_err(|_| AuthError::Unauthorized)?;

    Ok(token_data.claims.sub)
}
