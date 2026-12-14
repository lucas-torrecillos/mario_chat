use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;

use auth_service::api::build_router;
use auth_service::config::AppConfig;
use auth_service::state::AppState;

use axum::http::{HeaderValue, Method, header};
use tower_http::cors::{AllowOrigin, CorsLayer};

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
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            "http://localhost:4200".parse::<HeaderValue>()?,
            "http://localhost:8080".parse::<HeaderValue>()?,
        ]))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION, header::ACCEPT]);

    let app = build_router(state).layer(cors);

    let listener = TcpListener::bind(&config.http_bind_addr).await?;
    tracing::info!(addr = %config.http_bind_addr, "auth_service listening");

    axum::serve(listener, app).await?;
    Ok(())
}
