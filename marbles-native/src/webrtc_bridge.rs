//! WebRTC bridge — runs a tokio runtime on a background thread, hosts the
//! peerjs signaling client (WebSocket → `0.peerjs.com`) and a webrtc-rs
//! `RTCPeerConnection`. Incoming data-channel JSON frames are decoded into
//! `PeerMsg` and pushed onto a queue the game widget drains each frame.
//!
//! # Status
//!
//! This is a scaffold: the WebSocket + peer-connection setup is wired but
//! the signaling state machine (OFFER / ANSWER / ICE candidate exchange) is
//! still a TODO. The game runs without it — `Transport::is_connected()`
//! stays `false` and the ball doesn't move. Filling in the protocol is the
//! next step.
//!
//! See <https://github.com/peers/peerjs-server> for the wire format.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;

use marbles_core::net::protocol::PeerMsg;
use marbles_core::net::transport::{QueuedTransport, Transport};

pub struct BridgeHandle {
    _join: thread::JoinHandle<()>,
}

/// Spawn the bridge. Returns a handle that keeps the runtime alive for the
/// lifetime of the process.
pub fn spawn(
    peer_id: String,
    transport_slot: Rc<RefCell<Box<dyn Transport>>>,
) -> BridgeHandle {
    // Shared state that crosses the thread boundary. The async runtime
    // pushes incoming Tilt frames into `queue`; the paint thread drains via
    // `QueuedTransport`.
    let queue: Arc<Mutex<Vec<PeerMsg>>> = Arc::new(Mutex::new(Vec::new()));
    let connected: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));

    // Replace the model's NullTransport with a QueuedTransport pointing at
    // the same shared queue. The paint thread will drain it.
    *transport_slot.borrow_mut() = Box::new(QueuedTransport::new(
        queue.clone(),
        connected.clone(),
        peer_id.clone(),
    ));

    let q = queue.clone();
    let c = connected.clone();
    let id = peer_id.clone();
    let join = thread::Builder::new()
        .name("marbles-webrtc".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    eprintln!("marbles-native: tokio init failed: {err}");
                    return;
                }
            };
            runtime.block_on(async move {
                if let Err(err) = run_signaling(id, q, c).await {
                    eprintln!("marbles-native: signaling exited: {err}");
                }
            });
        })
        .expect("spawn webrtc thread");

    BridgeHandle { _join: join }
}

/// Connect to the peerjs cloud signaling server, register as `peer_id`, and
/// drive the peerjs protocol toward a single inbound peer (the phone).
///
/// TODO: this currently only opens the WebSocket and logs the handshake.
/// OFFER / ANSWER / CANDIDATE handling + webrtc-rs `RTCPeerConnection`
/// wiring are next. Until that lands the data channel never opens and the
/// game stays in the "Waiting for phone" state.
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
    eprintln!("marbles-native: opening peerjs signaling WebSocket {url}");

    let (ws_stream, _resp) = tokio_tungstenite::connect_async(&url)
        .await
        .map_err(|e| format!("ws connect: {e}"))?;
    let (mut write, mut read) = ws_stream.split();

    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                eprintln!("marbles-native: peerjs <- {text}");
                // TODO: parse JSON message envelope and dispatch:
                //   OPEN  → register webrtc-rs peer connection
                //   OFFER → set remote description, create answer, send back
                //   CANDIDATE → add ICE candidate to peer connection
                //   LEAVE → tear down peer connection
            }
            Ok(Message::Ping(payload)) => {
                let _ = write.send(Message::Pong(payload)).await;
            }
            Ok(Message::Close(_)) => break,
            Err(err) => {
                return Err(format!("ws read: {err}"));
            }
            _ => {}
        }
    }
    Ok(())
}
