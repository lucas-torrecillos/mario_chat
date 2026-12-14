pub mod protocol;
pub mod session;

use dashmap::DashMap;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;

use self::protocol::ServerMessage;

pub type SessionSender = mpsc::Sender<ServerMessage>;

#[derive(Debug, Clone)]
pub struct ClientSession {
    pub session_id: Uuid,
    pub user_id: Option<Uuid>,
    pub sender: SessionSender,
    pub subscriptions: HashSet<Uuid>,
}

#[derive(Clone, Default)]
pub struct ConnectionHub {
    /// session_id -> session active
    pub sessions: Arc<DashMap<Uuid, ClientSession>>,
    /// channel_id -> ensemble de session_id abonnés sur cette instance
    pub channel_subscribers: Arc<DashMap<Uuid, HashSet<Uuid>>>,
}

impl ConnectionHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, session_id: Uuid, sender: SessionSender) {
        self.sessions.insert(
            session_id,
            ClientSession {
                session_id,
                user_id: None,
                sender,
                subscriptions: HashSet::new(),
            },
        );
    }

    pub fn set_user(&self, session_id: Uuid, user_id: Uuid) {
        if let Some(mut entry) = self.sessions.get_mut(&session_id) {
            entry.user_id = Some(user_id);
        }
    }

    pub fn subscribe(&self, session_id: Uuid, channel_id: Uuid) {
        if let Some(mut entry) = self.sessions.get_mut(&session_id) {
            entry.subscriptions.insert(channel_id);
        }
        self.channel_subscribers
            .entry(channel_id)
            .or_default()
            .insert(session_id);
    }

    pub fn unsubscribe(&self, session_id: Uuid, channel_id: Uuid) {
        if let Some(mut entry) = self.sessions.get_mut(&session_id) {
            entry.subscriptions.remove(&channel_id);
        }
        if let Some(mut subs) = self.channel_subscribers.get_mut(&channel_id) {
            subs.remove(&session_id);
            if subs.is_empty() {
                drop(subs);
                self.channel_subscribers.remove(&channel_id);
            }
        }
    }

    pub fn unregister(&self, session_id: Uuid) -> Option<ClientSession> {
        let removed = self.sessions.remove(&session_id).map(|(_, s)| s)?;
        for channel_id in &removed.subscriptions {
            if let Some(mut subs) = self.channel_subscribers.get_mut(channel_id) {
                subs.remove(&session_id);
                if subs.is_empty() {
                    drop(subs);
                    self.channel_subscribers.remove(channel_id);
                }
            }
        }
        Some(removed)
    }

    /// Diffuse un message à tous les clients locaux abonnés à un salon
    pub async fn broadcast_to_channel(&self, channel_id: Uuid, msg: ServerMessage) {
        let targets: Vec<SessionSender> = self
            .channel_subscribers
            .get(&channel_id)
            .map(|subs| {
                subs.iter()
                    .filter_map(|sid| self.sessions.get(sid).map(|s| s.sender.clone()))
                    .collect()
            })
            .unwrap_or_default();

        for tx in targets {
            // try_send évite de bloquer la diffusion si un client a un buffer saturé
            if tx.try_send(msg.clone()).is_err() {
                tracing::warn!("Buffer WebSocket plein ou fermé pour un client");
            }
        }
    }
    pub fn disconnect_user(&self, user_id: Uuid) -> u32 {
    let target_ids: Vec<Uuid> = self
        .sessions
        .iter()
        .filter(|entry| entry.value().user_id == Some(user_id))
        .map(|entry| entry.key().clone())
        .collect();

    let mut closed = 0u32;
    for sid in target_ids {
        // Fermer le canal mpsc côté hub provoquera la fermeture du writer_task et du socket
        if let Some(removed) = self.unregister(sid) {
            drop(removed.sender);
            closed += 1;
        }
    }
    closed
}
}