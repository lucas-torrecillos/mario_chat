use chat_service::api::create_router;
use chat_service::config::Config;
use chat_service::database;
use std::process::ExitCode;
use tokio::net::TcpListener;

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

    //Router call
    let app = create_router();

    // Connect to PostgreSQL (to be shared with Axum)
    let pool = match database::connect(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            eprintln!("Failed to connect to PostgreSQL: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the service is connected to the database
    println!("Connected to PostgreSQL");

    //Listener
    let listener = match TcpListener::bind(config.address()).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Failed to bind Chat Service: {error}");
            return ExitCode::FAILURE;
        }
    };
    //To confirm the service is now up (or at least when it's serve)
    println!("Chat Service listening on {}", config.address());

    //Launching the API
    match axum::serve(listener, app).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Chat Service failed: {error}");
            ExitCode::FAILURE
        }
    }
}
