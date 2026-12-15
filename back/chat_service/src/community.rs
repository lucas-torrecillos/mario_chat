use axum::http::StatusCode;
use serde::Deserialize;
use tracing::error;
use uuid::Uuid;

use crate::state::AppState;

//Channel permissions provided by the Community Service
#[derive(Debug, Deserialize)]
pub struct ChannelPermissions {
    pub channel_id: Uuid,
    pub user_id: Uuid,
    pub can_read: bool,
    pub can_post: bool,
    pub can_moderate_messages: bool,
}

//Retrieve channel permissions for a specific user
pub async fn check_permissions(
    state: &AppState,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<ChannelPermissions, (StatusCode, &'static str)> {
    //Build the URL of the internal endpoint
    let url = format!(
        "{}/internal/channels/{}/permissions/{}",
        state.community_service_url.trim_end_matches('/'),
        channel_id,
        user_id,
    );
    //Send a request GET to community service
    let response = match state.http_client.get(url).header("x-internal-token", state.internal_service_token.as_str()).send().await {
        Ok(response) => response,
        Err(error) => {
            error!(%channel_id, %user_id, %error,"Failed to contact Community Service");
            return Err((StatusCode::SERVICE_UNAVAILABLE, "Community Service unavailable"));
        }
    };
    //Checks response
    match response.status().as_u16() {
        200 => {}
        404 => { return Err((StatusCode::NOT_FOUND, "Channel not found",)); }
        status => {
            error!(%channel_id, %user_id, %status,"Unexpected Community Service response");
            return Err((StatusCode::BAD_GATEWAY, "Community Service request failed"));
        }
    }
    //Get the permissions
    let permissions = match response.json::<ChannelPermissions>().await {
        Ok(permissions) => permissions,
        Err(error) => {
            error!(%channel_id, %user_id, %error,"Invalid Community Service response");
            return Err((StatusCode::BAD_GATEWAY, "Invalid Community Service response"));
        }
    };

    //Verify that the response matches the requested user and channel
    if permissions.channel_id != channel_id || permissions.user_id != user_id
    {
        error!(%channel_id, %user_id,"Community Service response mismatch");
        return Err((StatusCode::BAD_GATEWAY, "Invalid Community Service response",));
    }

    Ok(permissions)
}