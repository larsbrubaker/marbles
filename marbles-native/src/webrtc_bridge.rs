//! WebRTC bridge — peerjs signaling client + webrtc-rs `RTCPeerConnection`.
//!
//! Connects to peerjs's signaling cloud (`wss://0.peerjs.com/peerjs`), waits
//! for the phone's `OFFER`, builds a webrtc-rs `RTCPeerConnection`, replies
//! with an `ANSWER`, exchanges ICE candidates, and finally drains the data
//! channel into the `PeerMsg` queue the game widget reads each frame.
//!
//! The state machine mirrors what peerjs's own client lib does on the
//! receiving side. See <https://github.com/peers/peerjs-server> for the
//! envelope grammar and <https://github.com/peers/peerjs> for the
//! payload shape it expects.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use marbles_core::net::protocol::PeerMsg;
use marbles_core::net::transport::{QueuedTransport, Transport};
use serde_json::{json, Value};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

pub struct BridgeHandle {
    _signaling: JoinHandle<()>,
}

/// Spawn the bridge on the shared tokio runtime. Detached — lives for the
/// process lifetime.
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

    let join = runtime.spawn(async move {
        if let Err(err) = run_signaling(peer_id, queue, connected).await {
            eprintln!("marbles signaling exited: {err}");
        }
    });

    BridgeHandle { _signaling: join }
}

async fn run_signaling(
    peer_id: String,
    queue: Arc<Mutex<Vec<PeerMsg>>>,
    connected: Arc<Mutex<bool>>,
) -> Result<(), String> {
    use rand::Rng;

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

    let url =
        format!("wss://0.peerjs.com/peerjs?key=peerjs&id={peer_id}&token={token}&version=1.5.4");
    eprintln!("marbles signaling: opening {url}");

    let (ws_stream, _resp) = tokio_tungstenite::connect_async(&url)
        .await
        .map_err(|e| format!("ws connect: {e}"))?;
    let (mut ws_write, mut ws_read) = ws_stream.split();

    // Outbound channel: PeerConnection callbacks emit JSON strings; a
    // dedicated task drains the channel onto the WebSocket.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer_task = tokio::spawn(async move {
        while let Some(text) = out_rx.recv().await {
            if let Err(err) = ws_write.send(Message::Text(text)).await {
                eprintln!("marbles signaling: ws send failed: {err}");
                break;
            }
        }
    });

    // peerjs's signaling server expects {"type":"HEARTBEAT"} every few
    // seconds. Without it the server eventually evicts the peer — the
    // phone then sees `peer-unavailable` when it tries to dial us, even
    // though our TCP socket is still nominally open. peerjs's own client
    // sends one every 5s; we mirror that.
    let hb_tx = out_tx.clone();
    let heartbeat_task = tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
        loop {
            tick.tick().await;
            if hb_tx.send(r#"{"type":"HEARTBEAT"}"#.to_string()).is_err() {
                break;
            }
        }
    });

    // We lazily build the PeerConnection on the first OFFER. The metadata
    // needed to format outbound envelopes (remote peer id, connectionId)
    // is captured per-callback at OFFER time and lives in the closures the
    // PC's `on_ice_candidate` / `on_data_channel` handlers hold.
    let active_pc: Arc<Mutex<Option<Arc<RTCPeerConnection>>>> = Arc::new(Mutex::new(None));

    while let Some(msg) = ws_read.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                if let Err(err) = handle_envelope(
                    text.as_ref(),
                    &peer_id,
                    &out_tx,
                    &active_pc,
                    queue.clone(),
                    connected.clone(),
                )
                .await
                {
                    eprintln!("marbles signaling: dispatch error: {err}");
                }
            }
            Ok(Message::Ping(payload)) => {
                // tungstenite handles pong automatically when the writer
                // is alive; nothing to do.
                let _ = payload;
            }
            Ok(Message::Close(_)) => break,
            Err(err) => return Err(format!("ws read: {err}")),
            _ => {}
        }
    }

    drop(out_tx);
    heartbeat_task.abort();
    let _ = writer_task.await;
    Ok(())
}

async fn handle_envelope(
    text: &str,
    self_id: &str,
    out: &mpsc::UnboundedSender<String>,
    active_pc: &Arc<Mutex<Option<Arc<RTCPeerConnection>>>>,
    queue: Arc<Mutex<Vec<PeerMsg>>>,
    connected: Arc<Mutex<bool>>,
) -> Result<(), String> {
    let env: Value = serde_json::from_str(text).map_err(|e| format!("json: {e}"))?;
    let kind = env.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "OPEN" => {
            eprintln!("marbles signaling: registered as {self_id}");
            Ok(())
        }
        "OFFER" => {
            let src = env
                .get("src")
                .and_then(Value::as_str)
                .ok_or("OFFER missing src")?
                .to_string();
            let payload = env.get("payload").ok_or("OFFER missing payload")?;
            let sdp = payload
                .get("sdp")
                .and_then(|s| s.get("sdp"))
                .and_then(Value::as_str)
                .ok_or("OFFER missing payload.sdp.sdp")?
                .to_string();
            let connection_id = payload
                .get("connectionId")
                .and_then(Value::as_str)
                .ok_or("OFFER missing connectionId")?
                .to_string();

            let pc = build_peer_connection(
                src.clone(),
                connection_id.clone(),
                out.clone(),
                queue,
                connected,
            )
            .await?;

            let offer =
                RTCSessionDescription::offer(sdp).map_err(|e| format!("offer parse: {e}"))?;
            pc.set_remote_description(offer)
                .await
                .map_err(|e| format!("set_remote: {e}"))?;
            let answer = pc
                .create_answer(None)
                .await
                .map_err(|e| format!("create_answer: {e}"))?;
            pc.set_local_description(answer.clone())
                .await
                .map_err(|e| format!("set_local: {e}"))?;

            let envelope = json!({
                "type": "ANSWER",
                "dst": src,
                "payload": {
                    "sdp": { "sdp": answer.sdp, "type": "answer" },
                    "type": "data",
                    "connectionId": connection_id,
                    "browser": "marbles-rust",
                },
            });
            out.send(envelope.to_string())
                .map_err(|e| format!("send answer: {e}"))?;

            *active_pc.lock().unwrap() = Some(pc);
            let _ = (src, connection_id);
            Ok(())
        }
        "CANDIDATE" => {
            let payload = env.get("payload").ok_or("CANDIDATE missing payload")?;
            let cand = payload.get("candidate").ok_or("CANDIDATE missing inner")?;
            let candidate = cand
                .get("candidate")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sdp_mid = cand
                .get("sdpMid")
                .and_then(Value::as_str)
                .map(|s| s.to_string());
            let sdp_mline_index = cand
                .get("sdpMLineIndex")
                .and_then(Value::as_u64)
                .map(|n| n as u16);
            let init = RTCIceCandidateInit {
                candidate,
                sdp_mid,
                sdp_mline_index,
                username_fragment: cand
                    .get("usernameFragment")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string()),
            };
            let pc_opt = active_pc.lock().unwrap().clone();
            if let Some(pc) = pc_opt {
                pc.add_ice_candidate(init)
                    .await
                    .map_err(|e| format!("add_ice: {e}"))?;
            }
            Ok(())
        }
        "LEAVE" | "EXPIRE" => {
            *active_pc.lock().unwrap() = None;
            *connected.lock().unwrap() = false;
            Ok(())
        }
        other => {
            eprintln!("marbles signaling: ignoring {other}");
            Ok(())
        }
    }
}

async fn build_peer_connection(
    remote: String,
    connection_id: String,
    out: mpsc::UnboundedSender<String>,
    queue: Arc<Mutex<Vec<PeerMsg>>>,
    connected: Arc<Mutex<bool>>,
) -> Result<Arc<RTCPeerConnection>, String> {
    let api = APIBuilder::new().build();
    let config = RTCConfiguration {
        ice_servers: vec![RTCIceServer {
            urls: vec![
                "stun:stun.l.google.com:19302".to_string(),
                "stun:global.stun.twilio.com:3478".to_string(),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pc = Arc::new(
        api.new_peer_connection(config)
            .await
            .map_err(|e| format!("new_peer_connection: {e}"))?,
    );

    // Our own ICE candidates → peerjs CANDIDATE envelopes back to phone.
    let out_for_ice = out.clone();
    let remote_for_ice = remote.clone();
    let cid_for_ice = connection_id.clone();
    pc.on_ice_candidate(Box::new(move |c| {
        let out = out_for_ice.clone();
        let remote = remote_for_ice.clone();
        let cid = cid_for_ice.clone();
        Box::pin(async move {
            let Some(c) = c else {
                return;
            };
            let init = match c.to_json() {
                Ok(i) => i,
                Err(err) => {
                    eprintln!("marbles signaling: ice to_json: {err}");
                    return;
                }
            };
            let envelope = json!({
                "type": "CANDIDATE",
                "dst": remote,
                "payload": {
                    "candidate": {
                        "candidate": init.candidate,
                        "sdpMid": init.sdp_mid,
                        "sdpMLineIndex": init.sdp_mline_index,
                        "usernameFragment": init.username_fragment,
                    },
                    "type": "data",
                    "connectionId": cid,
                },
            });
            let _ = out.send(envelope.to_string());
        })
    }));

    // Inbound data channel: phone is the offerer + creates the channel.
    let queue_for_dc = queue.clone();
    let connected_for_dc = connected.clone();
    pc.on_data_channel(Box::new(move |dc| {
        let queue = queue_for_dc.clone();
        let connected = connected_for_dc.clone();
        Box::pin(async move {
            let label = dc.label().to_string();
            eprintln!("marbles signaling: data channel opening ({label})");

            let connected_open = connected.clone();
            dc.on_open(Box::new(move || {
                let connected = connected_open.clone();
                Box::pin(async move {
                    *connected.lock().unwrap() = true;
                    eprintln!("marbles signaling: data channel open");
                })
            }));

            let connected_close = connected.clone();
            dc.on_close(Box::new(move || {
                let connected = connected_close.clone();
                Box::pin(async move {
                    *connected.lock().unwrap() = false;
                    eprintln!("marbles signaling: data channel closed");
                })
            }));

            let stats = Arc::new(MessageStats::default());
            let stats_for_msg = stats.clone();
            dc.on_message(Box::new(move |msg: DataChannelMessage| {
                let queue = queue.clone();
                let stats = stats_for_msg.clone();
                Box::pin(async move {
                    let text = match std::str::from_utf8(&msg.data) {
                        Ok(t) => t,
                        Err(_) => {
                            stats.record_non_utf8();
                            eprintln!(
                                "marbles dc: dropped non-utf8 frame ({} bytes)",
                                msg.data.len()
                            );
                            return;
                        }
                    };
                    match PeerMsg::from_json(text) {
                        Some(parsed) => {
                            stats.record_parsed(&parsed, text);
                            if let Ok(mut q) = queue.lock() {
                                q.push(parsed);
                            }
                        }
                        None => {
                            stats.record_unparseable();
                            eprintln!("marbles dc: dropped unparseable frame: {text}");
                        }
                    }
                })
            }));
        })
    }));

    Ok(pc)
}

/// Per-data-channel counters so we can confirm at the console whether
/// `devicemotion` is actually firing on the phone. The first message of
/// each variant logs verbatim; subsequent messages just bump counters
/// and the running totals print once per second.
#[derive(Default)]
struct MessageStats {
    tilt: std::sync::atomic::AtomicU64,
    gyro: std::sync::atomic::AtomicU64,
    hello: std::sync::atomic::AtomicU64,
    bye: std::sync::atomic::AtomicU64,
    unparseable: std::sync::atomic::AtomicU64,
    non_utf8: std::sync::atomic::AtomicU64,
    last_log_secs: std::sync::atomic::AtomicU64,
    started_at: std::sync::OnceLock<std::time::Instant>,
}

impl MessageStats {
    fn now_secs(&self) -> u64 {
        let start = self.started_at.get_or_init(std::time::Instant::now);
        start.elapsed().as_secs()
    }

    fn record_parsed(&self, msg: &PeerMsg, raw_first_line: &str) {
        use std::sync::atomic::Ordering::Relaxed;
        let (counter, kind) = match msg {
            PeerMsg::Tilt { .. } => (&self.tilt, "tilt"),
            PeerMsg::Gyro { .. } => (&self.gyro, "gyro"),
            PeerMsg::Hello { .. } => (&self.hello, "hello"),
            PeerMsg::Bye => (&self.bye, "bye"),
        };
        let prev = counter.fetch_add(1, Relaxed);
        if prev == 0 {
            eprintln!("marbles dc: first {kind} frame: {raw_first_line}");
        }
        self.maybe_log_totals();
    }

    fn record_unparseable(&self) {
        self.unparseable
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.maybe_log_totals();
    }

    fn record_non_utf8(&self) {
        self.non_utf8
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.maybe_log_totals();
    }

    fn maybe_log_totals(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        let secs = self.now_secs();
        let last = self.last_log_secs.load(Relaxed);
        if secs == last {
            return;
        }
        // Race-free enough — at worst two threads both log on the same
        // second the first time around. We're a debug counter, not a
        // metric system.
        self.last_log_secs.store(secs, Relaxed);
        eprintln!(
            "marbles dc @ {secs}s: tilt={} gyro={} hello={} bye={} unparseable={} non-utf8={}",
            self.tilt.load(Relaxed),
            self.gyro.load(Relaxed),
            self.hello.load(Relaxed),
            self.bye.load(Relaxed),
            self.unparseable.load(Relaxed),
            self.non_utf8.load(Relaxed),
        );
    }
}
