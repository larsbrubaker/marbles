//! Shared Marbles widget tree and UI builders.
//!
//! Native and WASM shells build the game through this module instead of
//! constructing widgets directly. Platform crates own only OS/browser wiring;
//! every game screen, widget tree, and layout lives here.

use std::cell::RefCell;
use std::rc::Rc;

use agg_gui::App;

pub mod game_model;
pub mod marbles_widget;
pub mod qr_widget;

use crate::net::transport::{NullTransport, Transport};
use game_model::{GameModel, SharedModel};
use marbles_widget::MarblesWidget;

/// Handles returned by [`build_marbles_app`]. The model handle lets the
/// platform shell mutate state outside the widget tree; the transport
/// handle lets the shell hot-swap the [`Transport`] impl once WebRTC is
/// ready.
pub struct MarblesAppHandles {
    pub model: SharedModel,
    pub transport: Rc<RefCell<Box<dyn Transport>>>,
}

/// URL the QR code encodes — the phone scans this to reach the controller
/// page. The shell passes the production GitHub Pages URL on WASM, or a
/// localhost/LAN URL on native dev.
#[derive(Debug, Clone)]
pub struct PhoneUrl(pub String);

impl PhoneUrl {
    /// Build the full URL with the peer ID query param appended.
    pub fn with_peer(&self, peer_id: &str) -> String {
        let joiner = if self.0.contains('?') { '&' } else { '?' };
        format!("{}{}peer={}", self.0, joiner, peer_id)
    }
}

/// Build the shared Marbles app. The transport starts as a `NullTransport`;
/// the shell calls `MarblesAppHandles::transport.borrow_mut() = …` once
/// WebRTC is up.
pub fn build_marbles_app(phone_url: PhoneUrl) -> (App, MarblesAppHandles) {
    let transport: Rc<RefCell<Box<dyn Transport>>> =
        Rc::new(RefCell::new(Box::new(NullTransport::new())));
    let model = Rc::new(RefCell::new(GameModel::new(phone_url, transport.clone())));

    let root = MarblesWidget::new(model.clone());
    let app = App::new(Box::new(root));

    (
        app,
        MarblesAppHandles {
            model,
            transport,
        },
    )
}
