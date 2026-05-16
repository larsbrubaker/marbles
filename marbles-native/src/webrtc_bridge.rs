//! WebRTC bridge — runs on the shared tokio runtime. Hosts the peerjs
//! signaling client (WebSocket → `0.peerjs.com`) and a webrtc-rs
//! `RTCPeerConnection`. Incoming data-channel JSON frames decode to
//! `PeerMsg` and land on a queue the game widget drains each frame.
//!
//! # Status
//!
//! Scaffold: the WebSocket connects to peerjs's signaling cloud and we
//! log inbound envelopes. The OFFER / ANSWER / CANDIDATE state machine
//! and the webrtc-rs `RTCPeerConnection` wiring are still TODO. Until
//! that lands the game stays in "Waiting for phone".
//!
//! See <https://github.com/peers/peerjs-server> for the wire format.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use marbles_core::net::protocol::PeerMsg;
use marbles_core::net::transport::{QueuedTransport, Transport};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

pub struct BridgeHandle {
    _signaling: JoinHandle<()>,
}

/// Spawn the bridge on the shared tokio runtime. Returns a handle whose
/// drop is a no-op — the bg task is detached and lives for the life of
/// the runtime.
pub fn spawn_on(
    runtime: &Runtime,
    peer_id: String,
    transport_slot: Rc<RefCell<Box<dyn Transport>>>,
) -> BridgeHandle {
    let queue: Arc<Mutex<Vec<PeerMsg>>> = Arc::new(Mutex::new(Vec::new()));
    let connected: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));

    *transport_slot.borrow_mut() = Box::new(QueuedTransport::new(
        queue.clone(),
        connected.clone(),
        peer_id.clone(),
    ));

    let id = peer_id;
    let q = queue;
    let c = connected;
    let join = runtime.spawn(async move {
        if let Err(err) = run_signaling(id, q, c).await {
            eprintln!("marbles signaling exited: {err}");
        }
    });

    BridgeHandle { _signaling: join }
}

async fn run_signaling(
    peer_id: String,
    _queue: Arc<Mutex<Vec<PeerMsg>>>,
    _connected: Arc<Mutex<bool>>,
) -> Result<(), String> {
    use futures_util::{SinkExt, StreamExt};
    use rand::Rng;
    use tokio_tungstenite::tungstenite::Message;

    let token: String = {
        let mut rng = rand::thread_rng();
        (0..16)
            .map(|_| {
                let n: u8 = rng.gen_range(0..36);
                if n < 10 {
                    (b'0' + n) as char
                } else {
                    (b'a' + (n - 10)) as char
                }
            })
            .collect()
    };

    let url = format!(
        "wss://0.peerjs.com/peerjs?key=peerjs&id={peer_id}&token={token}&version=1.5.4"
    );
    eprintln!("marbles signaling: opening {url}");

    let (ws_stream, _resp) = tokio_tungstenite::connect_async(&url)
        .await
        .map_err(|e| format!("ws connect: {e}"))?;
    let (mut write, mut read) = ws_stream.split();

    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                eprintln!("marbles signaling <- {text}");
                // TODO: parse envelope and drive webrtc-rs peer connection.
            }
            Ok(Message::Ping(payload)) => {
                let _ = write.send(Message::Pong(payload)).await;
            }
            Ok(Message::Close(_)) => break,
            Err(err) => return Err(format!("ws read: {err}")),
            _ => {}
        }
    }
    Ok(())
}
