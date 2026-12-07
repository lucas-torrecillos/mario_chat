use shared_contracts::{PresenceStatus, RealtimeEvent};

#[tokio::main]
async fn main() {
    let otlp_endpoint = std::env::var("OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());

    // Garde `_guard` vivant jusqu'à la fin de `main` pour flusher les traces proprement
    let _guard = shared_telemetry::init_telemetry("community_service", &otlp_endpoint);

    tracing::info!("Démarrage de community_service");

    // Exemple d'utilisation d'un contrat partagé depuis `shared_contracts`
    let sample_status = PresenceStatus::Online;
    tracing::debug!(?sample_status, "Contrat de presence chargé");

    let _ = RealtimeEvent::TypingStart; // à completer avec tes structs/variants
}