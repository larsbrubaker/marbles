//! Tilt input state — smooths and gates phone accelerometer samples.
//!
//! Each [`crate::net::protocol::PeerMsg::Tilt`] sample is folded into the
//! current `force` vector via an exponential moving average. If no message
//! arrives for `STALE_AFTER`, the force decays to zero so the ball coasts to
//! a stop rather than being yanked by a stale value.

use web_time::Instant;

const SMOOTHING: f32 = 0.25;
const STALE_AFTER_SECS: f32 = 0.30;

/// Horizontal force vector applied to the ball, in N. Phone-flat == zero.
#[derive(Debug, Clone, Copy)]
pub struct TiltState {
    /// Horizontal force vector. X = phone X axis (left/right tilt),
    /// Z = phone Y axis (forward/back tilt). Y is unused (gravity owns it).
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

    /// Fold a fresh accelerometer sample into the smoothed force. Both
    /// components are in m/s² in the phone's device frame (phone-flat
    /// reports `(0, 0, 0)`).
    pub fn ingest(&mut self, ax: f32, _ay: f32, az: f32) {
        // Phone screen-up axes: positive X tilts right, positive Z tilts away
        // from the player. Multiply by ball mass + a feel scalar in the
        // caller; here we just track the raw smoothed input.
        self.force_x += (ax - self.force_x) * SMOOTHING;
        self.force_z += (az - self.force_z) * SMOOTHING;
        self.last_sample = Some(Instant::now());
    }

    /// Called each fixed step. Decays the force to zero when the phone has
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
