//! Shared mutable game state.
//!
//! Owns the rapier3d world, the tilt input, the fixed-timestep scheduler, a
//! smoothed camera target, the WebRTC transport handle, and ring buffers of
//! recent accel/gyro samples for the diagnostics window.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use agg_gui::{shared_frame_history, FixedTimestep, SharedFrameHistory};
use web_time::Instant;

use crate::app_mode::AppMode;
use crate::game::physics::{PhysicsTuning, PhysicsWorld};
use crate::game::tiles::{RandomTileGridConfig, TileGrid};
use crate::game::tilt::TiltState;
use crate::net::peer_id;
use crate::net::transport::Transport;
use crate::ui::PhoneUrl;

pub type SharedModel = Rc<RefCell<GameModel>>;

/// One timestamped 3-axis sample. `t` is seconds since the model was built,
/// which keeps the X axis of the diagnostics graphs monotonic regardless of
/// phone-side clock jumps.
#[derive(Debug, Clone, Copy)]
pub struct Sample3 {
    pub t: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// How many samples we keep in each ring buffer. 5 s at the phone's native
/// devicemotion rate (~60 Hz on iOS, ~50 Hz on Android) → ~300 entries.
pub const SAMPLE_HISTORY: usize = 300;

/// Smoothed camera that lerps its target toward the ball each fixed step.
#[derive(Debug, Clone, Copy)]
pub struct CameraPan {
    pub target_x: f32,
    pub target_z: f32,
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

    pub fn clamp_to_playfield(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
        pixels_per_meter: f32,
        playfield_w_m: f32,
        playfield_h_m: f32,
    ) {
        let half_view_w_m = viewport_w / pixels_per_meter * 0.5;
        let half_view_h_m = viewport_h / pixels_per_meter * 0.5;
        let max_x = (playfield_w_m * 0.5 - half_view_w_m).max(0.0);
        let max_z = (playfield_h_m * 0.5 - half_view_h_m).max(0.0);
        self.target_x = self.target_x.clamp(-max_x, max_x);
        self.target_z = self.target_z.clamp(-max_z, max_z);
    }
}

pub struct GameModel {
    pub physics: PhysicsWorld,
    pub tilt: TiltState,
    pub camera: CameraPan,
    pub timestep: FixedTimestep,
    pub last_paint: Option<Instant>,
    pub transport: Rc<RefCell<Box<dyn Transport>>>,
    pub phone_url: PhoneUrl,
    pub peer_id: String,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub pixels_per_meter: f32,
    /// Playfield size in meters. Independent of viewport — the playfield
    /// is fixed at construction so the world doesn't shrink/grow when
    /// the user resizes the OS window. Camera-follow scrolls.
    pub playfield_w_m: f32,
    pub playfield_h_m: f32,
    /// Visual heightmap tiles. Physics is currently flat; the tile grid
    /// is rendered orthographically as relief.
    pub tiles: TileGrid,
    /// Live-tunable physics parameters — edited by the tuning window.
    pub tuning: PhysicsTuning,
    /// Most recent accelerationIncludingGravity samples (m/s², device frame).
    pub accel_history: VecDeque<Sample3>,
    /// Most recent rotationRate samples (deg/s, device frame).
    pub gyro_history: VecDeque<Sample3>,
    /// Wall clock at construction time; sample `t` values are measured
    /// against this so the graph's x-axis is monotonic + bounded.
    pub started_at: Instant,
    /// Shared with the agg-gui `Window`'s `visible_cell` so the menu's
    /// Diagnostics toggle and the window's × button stay in sync.
    pub diagnostics_visible: Rc<Cell<bool>>,
    /// Same pattern for the Physics tuning window.
    pub tuning_visible: Rc<Cell<bool>>,
    /// And the Performance window.
    pub performance_visible: Rc<Cell<bool>>,
    /// Rolling frame-time samples — the platform shell pushes each
    /// completed frame's wall time; the Performance window's
    /// `PerformanceView` reads from it.
    pub frame_history: SharedFrameHistory,
    /// What role the local process is playing right now. Defaults to
    /// `Game`; flips to `Controller` once the in-app "connect to game"
    /// flow lands. Lives on the model so every widget can read it via
    /// the shared borrow without plumbing a separate handle.
    pub mode: AppMode,
}

impl GameModel {
    pub fn new(phone_url: PhoneUrl, transport: Rc<RefCell<Box<dyn Transport>>>) -> Self {
        let pixels_per_meter = 100.0;
        let viewport_w = 800.0;
        let viewport_h = 600.0;
        // Playfield is 4×4 of 1024×768 — much larger than viewport, so the
        // camera scrolls across a real world instead of bouncing the ball
        // off a tiny box.
        let playfield_w_m = 4096.0 / pixels_per_meter;
        let playfield_h_m = 3072.0 / pixels_per_meter;
        // 0.5 m parent tiles, each 3×3 sub-tiles → ~0.167 m sub-tile spacing.
        let tile_size_m = 0.5;
        let tiles = TileGrid::new_random(RandomTileGridConfig {
            playfield_w_m,
            playfield_h_m,
            tile_size_m,
            sub: 3,
            min_h_px: 1.0,
            max_h_px: 5.0,
            ppm: pixels_per_meter,
            seed: 0x00C0_FFEE_5EED,
        });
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
            playfield_w_m,
            playfield_h_m,
            tiles,
            tuning: PhysicsTuning::default(),
            accel_history: VecDeque::with_capacity(SAMPLE_HISTORY),
            gyro_history: VecDeque::with_capacity(SAMPLE_HISTORY),
            started_at: Instant::now(),
            diagnostics_visible: Rc::new(Cell::new(false)),
            tuning_visible: Rc::new(Cell::new(false)),
            performance_visible: Rc::new(Cell::new(false)),
            frame_history: shared_frame_history(),
            mode: AppMode::default(),
        }
    }

    pub fn resize_viewport(&mut self, w: f32, h: f32) {
        if (w - self.viewport_w).abs() < 0.5 && (h - self.viewport_h).abs() < 0.5 {
            return;
        }
        self.viewport_w = w;
        self.viewport_h = h;
        // Viewport changes do NOT resize the playfield — the world stays
        // a fixed 4096×3072 px regardless of how big the OS window is.
    }

    pub fn phone_url_with_peer(&self) -> String {
        self.phone_url.with_peer(&self.peer_id)
    }

    /// Seconds since `started_at`. Used as the X axis on every diagnostic
    /// graph.
    pub fn elapsed_secs(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32()
    }

    pub fn record_accel(&mut self, ax: f32, ay: f32, az: f32) {
        let t = self.elapsed_secs();
        push_capped(
            &mut self.accel_history,
            Sample3 {
                t,
                x: ax,
                y: ay,
                z: az,
            },
        );
    }

    pub fn record_gyro(&mut self, gx: f32, gy: f32, gz: f32) {
        let t = self.elapsed_secs();
        push_capped(
            &mut self.gyro_history,
            Sample3 {
                t,
                x: gx,
                y: gy,
                z: gz,
            },
        );
    }
}

fn push_capped(buf: &mut VecDeque<Sample3>, s: Sample3) {
    if buf.len() == SAMPLE_HISTORY {
        buf.pop_front();
    }
    buf.push_back(s);
}
