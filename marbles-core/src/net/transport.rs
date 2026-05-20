//! Transport trait for incoming peer messages.
//!
//! Implementations live in the platform shells:
//!   * `marbles-native`: webrtc-rs data channel → tokio mpsc → drained on
//!     the paint thread.
//!   * `marbles-wasm`: web-sys `RTCDataChannel` `onmessage` closure → a
//!     thread-local queue.

use std::sync::{Arc, Mutex};

use crate::net::protocol::PeerMsg;

const CONNECTION_STALE_SECS: f32 = 2.5;

/// Pull all queued messages out of the transport. Called once per paint
/// frame from the game widget. Implementations must be cheap and non-
/// blocking.
pub trait Transport: Send + 'static {
    fn drain(&mut self, sink: &mut Vec<PeerMsg>);
    fn is_connected(&self) -> bool;
    /// Short peer ID we advertise to the phone (encoded into the QR).
    fn peer_id(&self) -> &str;
}

/// A no-op transport used when the shell hasn't injected a real one yet
/// (e.g. early in startup or for unit tests). `is_connected()` returns
/// `false`, `drain()` is a no-op.
pub struct NullTransport {
    peer_id: String,
}

impl NullTransport {
    pub fn new() -> Self {
        Self {
            peer_id: "offline".to_string(),
        }
    }
}

impl Default for NullTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for NullTransport {
    fn drain(&mut self, _sink: &mut Vec<PeerMsg>) {}
    fn is_connected(&self) -> bool {
        false
    }
    fn peer_id(&self) -> &str {
        &self.peer_id
    }
}

/// A [`Transport`] backed by an `Arc<Mutex<Vec<PeerMsg>>>` queue that the
/// shell pushes into from its WebRTC callback. Both shells use this as the
/// concrete bridge between async event-driven WebRTC code and the
/// synchronous paint thread.
pub struct QueuedTransport {
    queue: Arc<Mutex<Vec<PeerMsg>>>,
    connected: Arc<Mutex<bool>>,
    last_seen: Arc<Mutex<Option<web_time::Instant>>>,
    peer_id: String,
}

impl QueuedTransport {
    pub fn new(
        queue: Arc<Mutex<Vec<PeerMsg>>>,
        connected: Arc<Mutex<bool>>,
        peer_id: String,
    ) -> Self {
        Self {
            queue,
            connected,
            last_seen: Arc::new(Mutex::new(None)),
            peer_id,
        }
    }
}

impl Transport for QueuedTransport {
    fn drain(&mut self, sink: &mut Vec<PeerMsg>) {
        if let Ok(mut q) = self.queue.lock() {
            if !q.is_empty() {
                if let Ok(mut seen) = self.last_seen.lock() {
                    *seen = Some(web_time::Instant::now());
                }
                if let Ok(mut connected) = self.connected.lock() {
                    *connected = true;
                }
            }
            sink.append(&mut q);
        }
    }
    fn is_connected(&self) -> bool {
        let Ok(mut connected) = self.connected.lock() else {
            return false;
        };
        if !*connected {
            return false;
        }
        let fresh = self
            .last_seen
            .lock()
            .ok()
            .and_then(|seen| *seen)
            .map(|seen| seen.elapsed().as_secs_f32() <= CONNECTION_STALE_SECS)
            .unwrap_or(false);
        if !fresh {
            *connected = false;
        }
        fresh
    }
    fn peer_id(&self) -> &str {
        &self.peer_id
    }
}
