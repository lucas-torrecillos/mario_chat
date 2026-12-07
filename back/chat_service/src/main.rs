use axum::{Router, routing::get};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    //Router
    let app = Router::new()
        //See related functions for details
        .route("/health", get(health));

    //Listener
    let listener = TcpListener::bind("0.0.0.0:8083")
        .await
        .expect("Failed to bind Chat Service");

    //To confirm the service is now up (or at least when it's serve)
    println!("Chat Service listening on port 8083");

    //Launching the api
    axum::serve(listener, app)
        .await
        .expect("Chat Service failed");
}

//Function to check if the microservice is running (for testing)
async fn health() -> &'static str {
    "Chat Service is running"
}
