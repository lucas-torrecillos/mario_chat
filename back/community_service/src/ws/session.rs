use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use shared_contracts::{RealtimeEvent, TypingIndicator};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{interval, sleep};
use uuid::Uuid;
use crate::state::AppState;
use shared_auth::JwtValidator;

use super::protocol::{ClientMessage, ServerMessage};


const HEARTBEAT_INTERVAL_MS: u64 = 30_000;
const HEARTBEAT_TIMEOUT_SECS: u64 = 45;
const SEND_BUFFER_SIZE: usize = 128;

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

#[tracing::instrument(skip(socket, state), fields(session_id = %Uuid::new_v4()))]
async fn handle_socket(socket: WebSocket, state: AppState)  {
    let session_id = Uuid::new_v4();
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<ServerMessage>(SEND_BUFFER_SIZE);

    state.hub.register(session_id, tx.clone());
    tracing::info!(%session_id, "Nouvelle connexion WebSocket");

    // 1. Envoi immédiat de HELLO avec l'intervalle de heartbeat attendu
    let _ = tx
        .send(ServerMessage::Hello {
            heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        })
        .await;

    // 2. Tâche d'écriture vers le client WebSocket
    let writer_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match serde_json::to_string(&msg) {
                Ok(json) => {
                    if ws_sender.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    tracing::error!(?err, "Erreur de sérialisation ServerMessage");
                }
            }
        }
        let _ = ws_sender.close().await;
    });

    // 3. Boucle de lecture + surveillance du heartbeat
    let mut current_user_id: Option<Uuid> = None;
    let mut heartbeat_ticker = interval(Duration::from_secs(HEARTBEAT_TIMEOUT_SECS));
    heartbeat_ticker.tick().await; // consomme le tick immédiat

    let jwt_validator = load_jwt_validator();

    loop {
        tokio::select! {
            // Timeout si aucun message / heartbeat reçu dans le délai imparti
            _ = heartbeat_ticker.tick() => {
                tracing::warn!(%session_id, ?current_user_id, "Timeout heartbeat, fermeture de la session");
                break;
            }

            incoming = ws_receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        // Toute activité valide réinitialise le compteur de timeout
                        heartbeat_ticker.reset();

                        match serde_json::from_str::<ClientMessage>(&text) {
                            Ok(ClientMessage::Heartbeat) => {
                                let _ = tx.try_send(ServerMessage::HeartbeatAck);
                            }
                           Ok(ClientMessage::Identify { token }) => {
                                match &jwt_validator {
                                    Some(validator) => match validator.validate(token.trim()) {
                                        Ok(claims) => {
                                            let user_id = claims.sub;
                                            current_user_id = Some(user_id);
                                            state.hub.set_user(session_id, user_id);
                                            let _ = tx.try_send(ServerMessage::Ready { user_id });
                                        }
                                        Err(err) => {
                                            tracing::warn!(%session_id, ?err, "JWT WebSocket invalide");
                                            let _ = tx.try_send(ServerMessage::Error {
                                                message: "Token JWT invalide ou expiré".to_string(),
                                            });
                                        }
                                    },
                                    None => {
                                        tracing::error!(%session_id, "JwtValidator non configuré (clé publique RSA manquante)");
                                        let _ = tx.try_send(ServerMessage::Error {
                                            message: "Authentification JWT indisponible côté serveur".to_string(),
                                        });
                                    }
                                }
                            }
                            Ok(ClientMessage::Subscribe { channel_id }) => {
                                state.hub.subscribe(session_id, channel_id);
                            }
                            Ok(ClientMessage::Unsubscribe { channel_id }) => {
                                state.hub.unsubscribe(session_id, channel_id);
                            }
                            Ok(ClientMessage::TypingStart { channel_id }) => {
                                if let Some(user_id) = current_user_id {
                                    let event = RealtimeEvent::TypingStart(TypingIndicator {
                                        channel_id,
                                        user_id,
                                        started_at: Utc::now(),
                                    });
                                    // Pour l'instant en local ; ensuite on publiera aussi via Redis Pub/Sub
                                    state.hub.broadcast_to_channel(
                                        channel_id,
                                        ServerMessage::Dispatch { event, extra: None },
                                    ).await;
                                }
                            }
                            Ok(ClientMessage::PresenceUpdate { status }) => {
                                tracing::debug!(%session_id, ?current_user_id, ?status, "PresenceUpdate reçu");
                                // Sera branché sur le module Présence + Redis TTL
                            }
                            Err(err) => {
                                let _ = tx.try_send(ServerMessage::Error {
                                    message: format!("Message WS invalide: {err}"),
                                });
                            }
                        }
                    }
                    Some(Ok(Message::Ping(_))) => {
                        heartbeat_ticker.reset();
                    }
                    Some(Ok(Message::Pong(_))) => {
                        heartbeat_ticker.reset();
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        tracing::info!(%session_id, "Connexion WebSocket fermée par le client");
                        break;
                    }
                    Some(Err(err)) => {
                        tracing::warn!(%session_id, ?err, "Erreur de lecture WebSocket");
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    // 4. Nettoyage propre de la session
    state.hub.unregister(session_id);
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), writer_task).await;
    let _ = sleep(Duration::from_millis(1)).await;
    tracing::info!(%session_id, ?current_user_id, "Session WebSocket nettoyée");
}   
fn load_jwt_validator() -> Option<JwtValidator> {
    let public_key_pem = std::env::var("JWT_PUBLIC_KEY_PEM")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("JWT_PUBLIC_KEY_PATH")
                .ok()
                .and_then(|path| std::fs::read_to_string(path).ok())
        })?;

    let issuer = std::env::var("JWT_ISSUER").unwrap_or_else(|_| "auth_service".to_string());
    let audience = std::env::var("JWT_AUDIENCE").unwrap_or_else(|_| "mario_chat".to_string());

    match JwtValidator::new(&public_key_pem, &issuer, &audience) {
        Ok(v) => Some(v),
        Err(err) => {
            tracing::error!(?err, "Impossible d'initialiser JwtValidator");
            None
        }
    }
}