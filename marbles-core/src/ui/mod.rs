//! Shared Marbles widget tree and UI builders.
//!
//! Native and WASM shells build the game through this module instead of
//! constructing widgets directly. Platform crates own only OS/browser wiring;
//! every game screen, widget tree, and layout lives here.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::widgets::{MenuBar, MenuEntry, MenuItem, PerformanceView, TopMenu, Window};
use agg_gui::{App, Rect, SharedFrameHistory};

pub mod diagnostics_widget;
pub mod game_model;
pub mod marbles_widget;
pub mod qr_widget;
pub mod tuning_widget;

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
    /// Same handle as `model.borrow().frame_history` — exposed
    /// separately so platform shells can push frame samples without
    /// re-borrowing the model on every render.
    pub frame_history: SharedFrameHistory,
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
    let (diag_visible, tuning_visible, perf_visible, frame_history) = {
        let m = model.borrow();
        (
            m.diagnostics_visible.clone(),
            m.tuning_visible.clone(),
            m.performance_visible.clone(),
            m.frame_history.clone(),
        )
    };

    // Top menu — agg-gui MenuBar dispatches a short action string on click.
    let diag_target = diag_visible.clone();
    let tuning_target = tuning_visible.clone();
    let perf_target = perf_visible.clone();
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
                vec![
                    MenuEntry::Item(MenuItem::action(
                        "Show diagnostics window",
                        "toggle_diagnostics",
                    )),
                    MenuEntry::Item(MenuItem::action("Show physics tuning", "toggle_tuning")),
                    MenuEntry::Item(MenuItem::action("Show performance", "toggle_performance")),
                ],
            ),
        ],
        move |action: &str| match action {
            "toggle_diagnostics" => diag_target.set(!diag_target.get()),
            "toggle_tuning" => tuning_target.set(!tuning_target.get()),
            "toggle_performance" => perf_target.set(!perf_target.get()),
            _ => {}
        },
    );

    let diag_widget = DiagnosticsWidget::new(model.clone(), font.clone());
    let diag_window = Window::new("Diagnostics", font.clone(), Box::new(diag_widget))
        .with_bounds(Rect::new(60.0, 60.0, 420.0, 460.0))
        .with_visible_cell(diag_visible)
        // Graphs read directly from ring buffers updated by the network
        // thread, so the framework can't observe the data change — flag
        // the window as live-content so it self-invalidates each frame
        // (auto-skipped when collapsed or hidden).
        .with_live_content(true);

    let tuning_panel = tuning_widget::build_tuning_panel(model.clone(), font.clone());
    let tuning_window = Window::new("Physics tuning", font.clone(), tuning_panel)
        .with_bounds(Rect::new(500.0, 60.0, 320.0, 360.0))
        .with_visible_cell(tuning_visible);

    let perf_view = PerformanceView::new(font.clone(), frame_history.clone())
        .with_padding(12.0)
        .with_sparkline_height(64.0)
        .with_history_redraw(true);
    let perf_window = Window::new("Performance", font.clone(), Box::new(perf_view))
        .with_bounds(Rect::new(60.0, 540.0, 360.0, 160.0))
        .with_visible_cell(perf_visible);

    let windows: Vec<Box<dyn agg_gui::Widget>> = vec![
        Box::new(diag_window),
        Box::new(tuning_window),
        Box::new(perf_window),
    ];

    let root = MarblesWidget::new(model.clone(), font, Box::new(menu_bar), windows);
    let app = App::new(Box::new(root));

    (
        app,
        MarblesAppHandles {
            model,
            transport,
            frame_history,
        },
    )
}
