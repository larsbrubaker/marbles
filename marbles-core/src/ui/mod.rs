//! Shared Marbles widget tree and UI builders.
//!
//! Native and WASM shells build the game through this module instead of
//! constructing widgets directly. Platform crates own only OS/browser wiring;
//! every game screen, widget tree, and layout lives here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::widgets::{MenuBar, MenuEntry, MenuItem, TopMenu, Window};
use agg_gui::{App, Rect};

pub mod diagnostics_widget;
pub mod game_model;
pub mod marbles_widget;
pub mod qr_widget;

use crate::net::transport::{NullTransport, Transport};
use diagnostics_widget::DiagnosticsWidget;
use game_model::{GameModel, SharedModel};
use marbles_widget::MarblesWidget;

const FONT_BYTES: &[u8] = include_bytes!("../../assets/CascadiaCode.ttf");

fn load_default_font() -> Arc<Font> {
    Arc::new(Font::from_slice(FONT_BYTES).expect("marbles default font"))
}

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
    pub fn with_peer(&self, peer_id: &str) -> String {
        let joiner = if self.0.contains('?') { '&' } else { '?' };
        format!("{}{}peer={}", self.0, joiner, peer_id)
    }
}

pub fn build_marbles_app(phone_url: PhoneUrl) -> (App, MarblesAppHandles) {
    let transport: Rc<RefCell<Box<dyn Transport>>> =
        Rc::new(RefCell::new(Box::new(NullTransport::new())));
    let model = Rc::new(RefCell::new(GameModel::new(phone_url, transport.clone())));

    let font = load_default_font();
    let diag_visible: Rc<Cell<bool>> = model.borrow().diagnostics_visible.clone();

    // Top menu — agg-gui MenuBar dispatches a short action string on click.
    let action_target = diag_visible.clone();
    let menu_bar = MenuBar::new(
        font.clone(),
        vec![
            TopMenu::new(
                "Options",
                vec![MenuEntry::Item(MenuItem::action("About Marbles", "about"))],
            ),
            TopMenu::new(
                "Help",
                vec![MenuEntry::Item(MenuItem::action("Open README", "help"))],
            ),
            TopMenu::new(
                "Diagnostics",
                vec![MenuEntry::Item(MenuItem::action(
                    "Show diagnostics window",
                    "toggle_diagnostics",
                ))],
            ),
        ],
        move |action: &str| {
            if action == "toggle_diagnostics" {
                action_target.set(!action_target.get());
            }
        },
    );

    let diag_widget = DiagnosticsWidget::new(model.clone(), font.clone());
    let diag_window = Window::new("Diagnostics", font.clone(), Box::new(diag_widget))
        .with_bounds(Rect::new(60.0, 60.0, 420.0, 460.0))
        .with_visible_cell(diag_visible);

    let root = MarblesWidget::new(
        model.clone(),
        font,
        Box::new(menu_bar),
        Box::new(diag_window),
    );
    let app = App::new(Box::new(root));

    (app, MarblesAppHandles { model, transport })
}
