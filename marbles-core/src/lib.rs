//! Marbles core — game logic, physics, and widgets.
//!
//! Target-agnostic. Compiles on native and `wasm32-unknown-unknown`. Both
//! shells inject a [`net::transport::Transport`] impl that drains incoming
//! WebRTC data-channel frames into a [`net::protocol::PeerMsg`] queue.

pub mod app_mode;
pub mod game;
pub mod net;
pub mod render;
pub mod ui;

pub use ui::{build_marbles_app, MarblesAppHandles};
