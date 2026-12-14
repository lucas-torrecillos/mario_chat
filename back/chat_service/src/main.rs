use chat_service::api::create_router;
use chat_service::config::Config;
use chat_service::database;
use chat_service::state::AppState;
use shared_telemetry::init_telemetry;
use std::process::ExitCode;
use tokio::net::TcpListener;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    //Importing configuration
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Failed to load configuration: {error}");
            return ExitCode::FAILURE;
        }
    };

    //Initialize telemetry
    let _telemetry_guard = match &config.otlp_endpoint {
        Some(endpoint) => Some(init_telemetry("chat_service", endpoint)),//If otlp is configured we use shared telemetry
        None => {//If not we use local terminal logs
            let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
            if let Err(error) = tracing_subscriber::fmt().with_env_filter(filter).try_init() {
                error!("Failed to initialize logging: {error}");
                return ExitCode::FAILURE;
            }
            None
        }
    };

    // Connect to PostgreSQL (to be shared with Axum)
    let pool = match database::connect(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            error!("Failed to connect to PostgreSQL: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the service is connected to the database
    info!("Connected to PostgreSQL");

    //Run database migrations
    match database::migrate(&pool).await {
        Ok(()) => info!("Database migrations completed"),
        Err(error) => {
            error!("Failed to run database migrations: {error}");
            return ExitCode::FAILURE;
        }
    }

    //Router call
    let state = AppState { pool }; //Initialize shared state
    let app = create_router(state);

    //Listener
    let listener = match TcpListener::bind(config.address()).await {
        Ok(listener) => listener,
        Err(error) => {
            error!("Failed to bind Chat Service: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the service is now up (or at least when it's serve)
    info!("Chat Service listening on {}", config.address());

    //Launching the API
    match axum::serve(listener, app).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            error!("Chat Service failed: {error}");
            ExitCode::FAILURE
        }
    }
}
