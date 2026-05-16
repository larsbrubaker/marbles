//! Shared mutable game state.
//!
//! The model owns: the rapier3d world, the tilt input, the fixed-timestep
//! scheduler, a smoothed camera target, and a handle to the platform-injected
//! `Transport`. Widgets borrow it briefly inside paint / event handlers.

use std::cell::RefCell;
use std::rc::Rc;

use agg_gui::FixedTimestep;
use web_time::Instant;

use crate::game::physics::PhysicsWorld;
use crate::game::tilt::TiltState;
use crate::net::peer_id;
use crate::net::transport::Transport;
use crate::ui::PhoneUrl;

pub type SharedModel = Rc<RefCell<GameModel>>;

/// Smoothed camera that lerps its target toward the ball each fixed step.
#[derive(Debug, Clone, Copy)]
pub struct CameraPan {
    /// World-space (x, z) the camera looks at.
    pub target_x: f32,
    pub target_z: f32,
    /// Per-step lerp factor (0..1). Larger = snappier follow.
    pub follow: f32,
}

impl Default for CameraPan {
    fn default() -> Self {
        Self {
            target_x: 0.0,
            target_z: 0.0,
            follow: 0.12,
        }
    }
}

impl CameraPan {
    pub fn tick_toward(&mut self, ball_x: f32, ball_z: f32) {
        self.target_x += (ball_x - self.target_x) * self.follow;
        self.target_z += (ball_z - self.target_z) * self.follow;
    }
}

pub struct GameModel {
    pub physics: PhysicsWorld,
    pub tilt: TiltState,
    pub camera: CameraPan,
    pub timestep: FixedTimestep,
    pub last_paint: Option<Instant>,
    /// `Transport` handle the widget reads each paint. `Rc<RefCell<Box<dyn …>>>`
    /// so the shell can swap implementations after WebRTC connects.
    pub transport: Rc<RefCell<Box<dyn Transport>>>,
    pub phone_url: PhoneUrl,
    pub peer_id: String,
    /// Last known viewport size in CSS pixels (for playfield scaling).
    pub viewport_w: f32,
    pub viewport_h: f32,
    /// Pixels per world-meter — drives playfield → world unit conversion.
    pub pixels_per_meter: f32,
}

impl GameModel {
    pub fn new(phone_url: PhoneUrl, transport: Rc<RefCell<Box<dyn Transport>>>) -> Self {
        let pixels_per_meter = 100.0;
        let viewport_w = 800.0;
        let viewport_h = 600.0;
        let playfield_w_m = viewport_w / pixels_per_meter;
        let playfield_h_m = viewport_h / pixels_per_meter;
        Self {
            physics: PhysicsWorld::new(playfield_w_m, playfield_h_m),
            tilt: TiltState::new(),
            camera: CameraPan::default(),
            timestep: FixedTimestep::new(),
            last_paint: None,
            transport,
            phone_url,
            peer_id: peer_id::generate(),
            viewport_w,
            viewport_h,
            pixels_per_meter,
        }
    }

    pub fn resize_viewport(&mut self, w: f32, h: f32) {
        if (w - self.viewport_w).abs() < 0.5 && (h - self.viewport_h).abs() < 0.5 {
            return;
        }
        self.viewport_w = w;
        self.viewport_h = h;
        let pw = w / self.pixels_per_meter;
        let ph = h / self.pixels_per_meter;
        self.physics.resize_playfield(pw, ph);
    }

    /// Full URL to encode into the QR code.
    pub fn phone_url_with_peer(&self) -> String {
        self.phone_url.with_peer(&self.peer_id)
    }
}
