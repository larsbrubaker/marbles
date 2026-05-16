//! Tilt input state — smooths and gates phone accelerometer samples.
//!
//! Each [`crate::net::protocol::PeerMsg::Tilt`] sample carries the phone's
//! `accelerationIncludingGravity` — m/s² in the device frame. Phone face-up
//! flat reads roughly `(0, 0, 9.81)`. We treat phone X → world +X and phone
//! Y → world +Z, then negate so a tilt in a direction pushes the ball in
//! the *same* direction (positive X tilts rightward → gravity reads -ax →
//! we want +force_x).
//!
//! Stale samples (no message for ~300 ms) decay the smoothed force to zero.

use web_time::Instant;

const SMOOTHING: f32 = 0.25;
const STALE_AFTER_SECS: f32 = 0.30;

/// Horizontal force vector applied to the ball, in N (per unit mass).
#[derive(Debug, Clone, Copy)]
pub struct TiltState {
    pub force_x: f32,
    pub force_z: f32,
    last_sample: Option<Instant>,
}

impl Default for TiltState {
    fn default() -> Self {
        Self::new()
    }
}

impl TiltState {
    pub fn new() -> Self {
        Self {
            force_x: 0.0,
            force_z: 0.0,
            last_sample: None,
        }
    }

    /// Fold a fresh `accelerationIncludingGravity` sample into the smoothed
    /// force. Gravity itself (the +Z component on the device) is discarded;
    /// horizontal tilt produces the (ax, ay) components we map to the
    /// world plane.
    pub fn ingest(&mut self, ax: f32, ay: f32, _az: f32) {
        let target_x = -ax;
        let target_z = -ay;
        self.force_x += (target_x - self.force_x) * SMOOTHING;
        self.force_z += (target_z - self.force_z) * SMOOTHING;
        self.last_sample = Some(Instant::now());
    }

    /// Called each fixed step. Decays the force to zero if the phone has
    /// gone silent so the ball stops rather than coasting on a stale value.
    pub fn tick(&mut self, _dt: f32) {
        let stale = self
            .last_sample
            .map(|t| t.elapsed().as_secs_f32() > STALE_AFTER_SECS)
            .unwrap_or(true);
        if stale {
            self.force_x *= 0.85;
            self.force_z *= 0.85;
            if self.force_x.abs() < 0.001 {
                self.force_x = 0.0;
            }
            if self.force_z.abs() < 0.001 {
                self.force_z = 0.0;
            }
        }
    }
}
