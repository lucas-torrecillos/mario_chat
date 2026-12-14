use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use community_service::api::create_router;
use community_service::config::Config;
use community_service::database::connect_and_migrate;
use community_service::state::AppState;

use shared_contracts::{PresenceStatus, RealtimeEvent};
use shared_telemetry::TelemetryGuard;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = init_realtime_telemetry();
    let config = Config::from_env()?;
    let pool = connect_and_migrate(&config.database_url).await?;
    let state = AppState {
        pool,
        config: config.clone(),
    };

    let listener = TcpListener::bind(&config.address()).await?;
    tracing::info!(address = %config.address(), "Community Service listening");
    axum::serve(listener, create_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("Community Service stopped gracefully");
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("Shutdown signal received");
}

fn init_realtime_telemetry() -> Option<TelemetryGuard> {
    let guard = match std::env::var("OTLP_ENDPOINT") {
        Ok(endpoint) if !endpoint.trim().is_empty() => {
            Some(shared_telemetry::init_telemetry(
                "community_service",
                &endpoint,
            ))
        }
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
    // Exemple d'utilisation d'un contrat partagé
    let sample_status = PresenceStatus::Online;
    tracing::debug!(?sample_status, "Contrat de presence chargé");
    let _ = RealtimeEvent::TypingStart; // à compléter
    guard
}