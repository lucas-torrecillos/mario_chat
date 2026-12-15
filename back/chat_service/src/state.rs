use sqlx::PgPool;
use shared_auth::JwtValidator;
use std::sync::Arc;
use shared_contracts::proto::realtime::v1::realtime_service_client::RealtimeServiceClient;
use tonic::transport::Channel;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_validator: Arc<JwtValidator>,
    pub http_client: reqwest::Client,
    pub community_service_url: String,
    pub realtime_client: RealtimeServiceClient<Channel>,
    pub internal_service_token: String,
}