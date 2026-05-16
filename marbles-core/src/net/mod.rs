//! Networking — WebRTC transport abstraction + peer message schema.
//!
//! Platform shells own the actual WebRTC stack and signaling client. They feed
//! decoded [`protocol::PeerMsg`]s through the [`transport::Transport`] trait
//! and core consumes them once per fixed-step.

pub mod peer_id;
pub mod protocol;
pub mod transport;
