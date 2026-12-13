use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;

use auth_service::api::build_router;
use auth_service::config::AppConfig;
use auth_service::state::AppState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,auth_service=debug".into()),
        )
        .json()
        .init();

    let config = AppConfig::from_env()?;

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    let redis_client = redis::Client::open(config.redis_url.as_str())?;

    let state = AppState::new(config.clone(), pool, redis_client);
    let app = build_router(state);

    let listener = TcpListener::bind(&config.http_bind_addr).await?;
    tracing::info!(addr = %config.http_bind_addr, "auth_service listening");

    axum::serve(listener, app).await?;
    Ok(())
}
