use axum::{Router, routing::get};
use chat_service::api::create_router;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    //Router call
    let app = create_router();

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
