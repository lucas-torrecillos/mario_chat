use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use community_service::api::create_router;
use community_service::config::Config;
use community_service::database::connect_and_migrate;
use community_service::state::AppState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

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
