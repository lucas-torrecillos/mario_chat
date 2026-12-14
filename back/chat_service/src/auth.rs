use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
};
use uuid::Uuid;

use crate::state::AppState;

//Auth extracted from a validated JWT
pub struct AuthenticatedUser {
    pub user_id: Uuid,
}

impl FromRequestParts<AppState> for AuthenticatedUser {
    type Rejection = (StatusCode, &'static str);

    //Breaks down the HTTP request in its parts (headers and metadata)
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        //Retrieve the Authorization header
        let authorization = parts
            .headers//Get the headers
            .get(AUTHORIZATION)//Get the header named AUTHORIZATION as it is the bearer of the token
            .and_then(|value| value.to_str().ok())//Gets the other values
            .ok_or((StatusCode::UNAUTHORIZED, "Missing or invalid Authorization header"))?;//Because it needs a Result

        // Extract the Bearer token
        let token = authorization
            .strip_prefix("Bearer ")//Removes the text before the token
            .ok_or((StatusCode::UNAUTHORIZED, "Invalid authorization scheme",))?;//Because it needs a Result

        // Validate the JWT
        let claims = state.jwt_validator
            .validate(token)
            .map_err(|_| (StatusCode::UNAUTHORIZED, "Invalid or expired access token",))?;//Makes an HTTP error from JWT error

        Ok(Self {user_id: claims.sub})
    }
}