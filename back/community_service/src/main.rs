mod grpc;
mod presence;
mod pubsub;
mod ws;

use axum::{routing::get, Router};
use presence::PresenceManager;
use pubsub::{run_pubsub_listener, PubSubBus};
use std::net::SocketAddr;
use ws::{session::ws_handler, ConnectionHub};

#[derive(Clone)]
pub struct AppState {
    pub hub: ConnectionHub,
    pub presence: PresenceManager,
    pub pubsub: PubSubBus,
}

#[tokio::main]
async fn main() {
    let otlp_endpoint = std::env::var("OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());
    let redis_url = std::env::var("REDIS_URL")
        .unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());

    let _guard = shared_telemetry::init_telemetry("community_service", &otlp_endpoint);

    let hub = ConnectionHub::new();
    let presence = PresenceManager::new(&redis_url)
        .await
        .expect("Impossible d'initialiser PresenceManager");
    let pubsub = PubSubBus::new(&redis_url)
        .await
        .expect("Impossible d'initialiser PubSubBus");

    tokio::spawn(run_pubsub_listener(redis_url, hub.clone()));

    let state = AppState {
        hub,
        presence,
        pubsub,
    };
    let grpc_addr: SocketAddr = std::env::var("GRPC_ADDR")
    .unwrap_or_else(|_| "0.0.0.0:50051".to_string())
    .parse()
    .expect("GRPC_ADDR invalide");

    let grpc_state = state.clone();
    tokio::spawn(async move {
        if let Err(err) = grpc::serve_grpc(grpc_addr, grpc_state).await {
            tracing::error!(?err, "Erreur serveur gRPC");
        }
    });

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    tracing::info!(%addr, "Serveur community_service démarré");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Impossible de binder le port WS");

    axum::serve(listener, app)
        .await
        .expect("Erreur serveur axum");
}