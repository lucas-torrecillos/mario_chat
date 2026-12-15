use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use community_service::api::create_router;
use community_service::config::Config;
use community_service::database::connect_and_migrate;
use community_service::grpc::serve_grpc;
use community_service::presence::PresenceManager;
use community_service::pubsub::{run_pubsub_listener, PubSubBus};
use community_service::state::AppState;
use community_service::ws::ConnectionHub;

use shared_telemetry::TelemetryGuard;

use std::sync::Arc;
use shared_auth::JwtValidator;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = init_realtime_telemetry();
    let config = Config::from_env()?;
    let jwt_validator = Arc::new(JwtValidator::new(
        &config.jwt_public_key_pem,
        &config.jwt_issuer,
        &config.jwt_audience,
    )?);
    let pool = connect_and_migrate(&config.database_url).await?;

    let redis_url = std::env::var("REDIS_URL")
        .unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());

    let redis = redis::Client::open(redis_url.as_str())?;
    let hub = ConnectionHub::new();
    let presence = PresenceManager::new(&redis_url).await?;
    let pubsub = PubSubBus::new(&redis_url).await?;
    let jwt_validator = community_service::ws::session::load_jwt_validator().map(Arc::new);

    tokio::spawn(run_pubsub_listener(redis_url.clone(), hub.clone()));

    let state = AppState {
        pool,
        config: config.clone(),
        redis,
        hub,
        presence,
        pubsub,
        jwt_validator,
    };

    let grpc_addr: SocketAddr = std::env::var("GRPC_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:50051".to_string())
        .parse()?;
    let grpc_state = state.clone();
    tokio::spawn(async move {
        if let Err(err) = serve_grpc(grpc_addr, grpc_state).await {
            tracing::error!(error = %err, "Erreur du serveur gRPC RealtimeService");
        }
    });

    let listener = TcpListener::bind(&config.address()).await?;
    tracing::info!(address = %config.address(), "Community Service listening");
    axum::serve(listener, create_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("Community Service stopped gracefully");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                let _ = sig.recv().await;
            }
            Err(err) => {
                tracing::warn!(?err, "Impossible d'enregistrer le gestionnaire SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => tracing::info!("SIGINT / Ctrl+C received, starting graceful shutdown"),
        _ = terminate => tracing::info!("SIGTERM received, starting graceful shutdown"),
    }
}

fn init_realtime_telemetry() -> Option<TelemetryGuard> {
    let guard = match std::env::var("OTLP_ENDPOINT") {
        Ok(endpoint) if !endpoint.trim().is_empty() => Some(shared_telemetry::init_telemetry(
            "community_service",
            &endpoint,
        )),
        _ => {
            tracing_subscriber::fmt()
                .json()
                .with_env_filter(
                    EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| EnvFilter::new("info")),
                )
                .init();

            None
        }
    };
    tracing::info!("Démarrage de community_service");
    guard
}