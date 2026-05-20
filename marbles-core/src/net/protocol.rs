//! Peer-to-peer message schema.
//!
//! Messages flow phone → game on a single WebRTC data channel as
//! line-delimited JSON. Both shells decode bytes → `PeerMsg` and hand the
//! result to [`crate::net::transport::Transport::drain`].

use serde::{Deserialize, Serialize};

/// One message from phone to game.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PeerMsg {
    /// Initial greeting from the phone once the data channel opens.
    Hello {
        phone_id: String,
        #[serde(default)]
        mobile: Option<bool>,
        #[serde(default)]
        dpr: Option<f32>,
        #[serde(default)]
        high_dpi: Option<bool>,
    },
    /// `DeviceMotionEvent.accelerationIncludingGravity` — m/s² in the phone's
    /// device frame. Phone face-up flat reads roughly `(0, 0, 9.81)`; tilt
    /// shifts the projection.
    Tilt {
        ax: f32,
        ay: f32,
        az: f32,
        /// Phone-side `performance.now()` at the time of the sample (ms).
        t_ms: f64,
    },
    /// `DeviceMotionEvent.rotationRate` — deg/s in the phone's device frame.
    /// Used by the diagnostics view; not consumed by the physics step.
    Gyro {
        gx: f32,
        gy: f32,
        gz: f32,
        t_ms: f64,
    },
    /// Optional: phone disconnecting cleanly.
    Bye,
}

impl PeerMsg {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("serialize PeerMsg")
    }

    pub fn from_json(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }
}
