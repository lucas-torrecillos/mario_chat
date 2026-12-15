use shared_contracts::proto::realtime::v1::{
    publish_event_request::Target,
    realtime_service_server::{RealtimeService, RealtimeServiceServer},
    DisconnectUserRequest, DisconnectUserResponse, GetPresencesRequest, GetPresencesResponse,
    PresenceStatus as ProtoPresenceStatus, PublishEventRequest, PublishEventResponse,
    UserPresence,
};
use shared_contracts::{PresenceStatus, RealtimeEvent};
use std::net::SocketAddr;
use tonic::{Request, Response, Status};
use uuid::Uuid;
use std::sync::Arc;
use tonic::service::Interceptor;

use crate::state::AppState;

pub struct RealtimeGrpcService {
    state: AppState,
}

impl RealtimeGrpcService {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn map_status_to_proto(status: PresenceStatus) -> i32 {
    let proto_enum = match status {
        PresenceStatus::Online => ProtoPresenceStatus::Online,
        PresenceStatus::Idle => ProtoPresenceStatus::Idle,
        PresenceStatus::Dnd => ProtoPresenceStatus::Dnd,
        PresenceStatus::Offline => ProtoPresenceStatus::Offline,
    };
    proto_enum as i32
}
#[derive(Clone)]
struct InternalTokenInterceptor {
    expected_token: Arc<String>,
}

impl Interceptor for InternalTokenInterceptor {
    fn call(&mut self, request: Request<()>) -> Result<Request<()>, Status> {
        let provided = request
            .metadata()
            .get("x-internal-token")
            .and_then(|val| val.to_str().ok())
            .ok_or_else(|| Status::unauthenticated("Missing x-internal-token metadata"))?;

        if !constant_time_eq(provided.as_bytes(), self.expected_token.as_bytes()) {
            return Err(Status::unauthenticated("Invalid x-internal-token"));
        }

        Ok(request)
    }
}

#[tonic::async_trait]
impl RealtimeService for RealtimeGrpcService {
    async fn publish_event(
        &self,
        request: Request<PublishEventRequest>,
    ) -> Result<Response<PublishEventResponse>, Status> {
        let req = request.into_inner();

        let event: RealtimeEvent = serde_json::from_slice(&req.payload_json)
            .map_err(|e| Status::invalid_argument(format!("payload_json invalide: {e}")))?;

        match req.target {
            Some(Target::ChannelId(raw_id)) => {
                let channel_id = Uuid::parse_str(&raw_id)
                    .map_err(|_| Status::invalid_argument("channel_id n'est pas un UUID valide"))?;

                self.state
                    .pubsub
                    .publish_channel_event(channel_id, event)
                    .await
                    .map_err(|e| Status::internal(format!("Erreur Redis Pub/Sub: {e}")))?;
            }
            Some(Target::GuildId(_guild_id)) => {
                tracing::debug!(event_type = %req.event_type, "Diffusion guild_id reçue via gRPC");
            }
            Some(Target::UserId(raw_user_id)) => {
                let target_user_id = Uuid::parse_str(&raw_user_id)
                    .map_err(|_| Status::invalid_argument("user_id n'est pas un UUID valide"))?;

                let msg = crate::ws::protocol::ServerMessage::Dispatch { event, extra: None };
                for entry in self.state.hub.sessions.iter() {
                    if entry.value().user_id == Some(target_user_id) {
                        let _ = entry.value().sender.try_send(msg.clone());
                    }
                }
            }
            None => {
                return Err(Status::invalid_argument("target est requis dans PublishEventRequest"));
            }
        }

        Ok(Response::new(PublishEventResponse { delivered: true }))
    }

    async fn get_presences(
        &self,
        request: Request<GetPresencesRequest>,
    ) -> Result<Response<GetPresencesResponse>, Status> {
        let req = request.into_inner();
        let mut presences = Vec::with_capacity(req.user_ids.len());

        for raw_id in req.user_ids {
            let user_id = Uuid::parse_str(&raw_id)
                .map_err(|_| Status::invalid_argument(format!("user_id invalide: {raw_id}")))?;

            let update = self
                .state
                .presence
                .get_presence(user_id)
                .await
                .map_err(|e| Status::internal(format!("Erreur lecture présence Redis: {e}")))?;

            presences.push(UserPresence {
                user_id: update.user_id.to_string(),
                status: map_status_to_proto(update.status),
                updated_at_unix: update.updated_at.timestamp(),
            });
        }

        Ok(Response::new(GetPresencesResponse { presences }))
    }

    async fn disconnect_user(
        &self,
        request: Request<DisconnectUserRequest>,
    ) -> Result<Response<DisconnectUserResponse>, Status> {
        let req = request.into_inner();
        let user_id = Uuid::parse_str(&req.user_id)
            .map_err(|_| Status::invalid_argument("user_id n'est pas un UUID valide"))?;

        tracing::info!(%user_id, reason = %req.reason, "Déconnexion utilisateur demandée via gRPC");
        let sessions_closed = self.state.hub.disconnect_user(user_id);

        Ok(Response::new(DisconnectUserResponse { sessions_closed }))
    }
}

pub async fn serve_grpc(addr: SocketAddr, state: AppState) -> Result<(), tonic::transport::Error> {
    let expected_token = std::env::var("INTERNAL_SERVICE_TOKEN").unwrap_or_default();
    if expected_token.is_empty() {
        tracing::warn!("INTERNAL_SERVICE_TOKEN est vide : les appels gRPC internes seront rejetés");
    }

    let interceptor = InternalTokenInterceptor {
        expected_token: Arc::new(expected_token),
    };

    let service = RealtimeServiceServer::with_interceptor(
        RealtimeGrpcService::new(state),
        interceptor,
    );

    tracing::info!(%addr, "Serveur gRPC RealtimeService démarré (protégé par x-internal-token)");

    tonic::transport::Server::builder()
        .add_service(service)
        .serve(addr)
        .await
}
#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn constant_time_eq_matches_identical_slices() {
        assert!(constant_time_eq(b"secret-token-123", b"secret-token-123"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn constant_time_eq_rejects_different_or_different_length_slices() {
        assert!(!constant_time_eq(b"secret-token-123", b"secret-token-124"));
        assert!(!constant_time_eq(b"secret-token-123", b"secret-token-12"));
        assert!(!constant_time_eq(b"abc", b""));
    }
}