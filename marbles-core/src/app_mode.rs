//! Runtime role of the current Marbles process.
//!
//! A single Marbles build hosts both roles — game-mode (renders the
//! playfield, runs physics, accepts inbound tilt) and controller-mode
//! (renders a joystick, sends outbound tilt) — switching between them
//! based on how the local peer is being used right now. See the
//! "Mode switching" section in `CLAUDE.md` for the broader design.
//!
//! # Why this lives in `marbles-core`, not in a shell
//!
//! Mode is a game-state concept. Shells (`marbles-native`, `marbles-wasm`)
//! must stay platform-only and never make policy decisions. They build the
//! same `App` either way; the widget tree consults `AppMode` and shows the
//! right surface.
//!
//! # Current state
//!
//! The transition logic is **not yet wired up** — `GameModel` always sits
//! in `AppMode::Game`. The enum is scaffolded so widget code can start
//! reading it without later having to touch every callsite when the
//! transition fires. The next milestone is:
//!
//! 1. A "Connect to game" affordance in the menu (or main scene) that
//!    flips `mode` to `Controller { remote_peer }` and tears down the
//!    incoming-peer registration.
//! 2. An in-app QR camera scan that fills `remote_peer` automatically.
//! 3. A controller widget tree (virtual joystick) that the root paints
//!    while in `Controller` mode.
//! 4. Disconnect handling that flips back to `Game`.

/// The role the local process is currently playing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMode {
    /// We render the playfield, advertise our peer ID on the cloud, and
    /// receive tilt from whatever connects to us. This is the default.
    Game,
    /// We connected outbound to another peer's game and are streaming
    /// joystick / tilt frames to it. `remote_peer_id` is the destination
    /// peer's ID as advertised on peerjs cloud.
    Controller { remote_peer_id: String },
}

impl Default for AppMode {
    fn default() -> Self {
        Self::Game
    }
}

impl AppMode {
    /// True iff the local app should render the game playfield.
    pub fn is_game(&self) -> bool {
        matches!(self, Self::Game)
    }

    /// True iff the local app should render the controller surface.
    pub fn is_controller(&self) -> bool {
        matches!(self, Self::Controller { .. })
    }
}
