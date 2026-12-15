use chat_service::api::create_router;
use chat_service::config::Config;
use chat_service::database;
use chat_service::state::AppState;
use shared_telemetry::init_telemetry;
use std::process::ExitCode;
use tokio::net::TcpListener;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use shared_auth::JwtValidator;
use std::sync::Arc;
use std::time::Duration;
use shared_contracts::proto::realtime::v1::realtime_service_client::RealtimeServiceClient;
use tonic::transport::Endpoint;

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
        Some(endpoint) => Some(init_telemetry("chat_service", endpoint)), //If otlp is configured we use shared telemetry
        None => { //If not we use local terminal logs
            let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
            if let Err(error) = tracing_subscriber::fmt().with_env_filter(filter).try_init() {
                error!("Failed to initialize logging: {error}");
                return ExitCode::FAILURE;
            }
            None
        }
    };

    //Initialize JWT validator
    let jwt_validator = match JwtValidator::new(&config.jwt_public_key_pem, &config.jwt_issuer, &config.jwt_audience) {
        Ok(validator) => Arc::new(validator),
        Err(error) => {
            error!("Failed to initialize JWT validator: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the JWT validator is initialized
    info!("JWT validator initialized");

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

    // Initialize HTTP client
    let http_client = match reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2)) //Timeout config for connexion
        .timeout(Duration::from_secs(5)) //Timeout config for request
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            error!("Failed to initialize HTTP client: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the HTTP client is initialized
    info!("HTTP client initialized");

    //Initialize gRPC client
    let realtime_endpoint = match Endpoint::from_shared(config.realtime_service_url.clone()) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            error!("Invalid Realtime Service URL: {error}");
            return ExitCode::FAILURE;
        }
    };
    let realtime_channel = realtime_endpoint
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .connect_lazy();
    let realtime_client = RealtimeServiceClient::new(realtime_channel);
    //To confirm the gRPC client is initialized
    info!("Realtime gRPC client initialized");

    //Router call
    let state = AppState {//Initialize shared state
        pool,
        jwt_validator,
        http_client,
        community_service_url: config.community_service_url.clone(),
        realtime_client,
        internal_service_token: config.internal_service_token.clone(),
    };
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
