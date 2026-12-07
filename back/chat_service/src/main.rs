use chat_service::api::create_router;
use tokio::net::TcpListener;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    //Router call
    let app = create_router();

    //Listener
    let listener = match TcpListener::bind("0.0.0.0:8083").await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Failed to bind Chat Service: {error}");
            return ExitCode::FAILURE;
        }
    };

    //To confirm the service is now up (or at least when it's serve)Confirm that the listener is ready
    println!("Chat Service listening on port 8083");

    //Launching the API
    match axum::serve(listener, app).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Chat Service failed: {error}");
            ExitCode::FAILURE
        }
    }
}