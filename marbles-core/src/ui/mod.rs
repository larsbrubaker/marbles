//! Shared Marbles widget tree and UI builders.
//!
//! Native and WASM shells build the game through this module instead of
//! constructing widgets directly. Platform crates own only OS/browser wiring;
//! every game screen, widget tree, and layout lives here.

use std::cell::{Cell, RefCell};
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
    pub window_layout: MarblesWindowLayoutHandles,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct MarblesWindowState {
    pub open: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

impl MarblesWindowState {
    fn to_rect(self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }

    fn is_valid(self) -> bool {
        self.width > 0.0 && self.height > 0.0
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MarblesUiState {
    pub diagnostics: MarblesWindowState,
    pub tuning: MarblesWindowState,
    pub performance: MarblesWindowState,
}

impl Default for MarblesUiState {
    fn default() -> Self {
        Self {
            diagnostics: MarblesWindowState {
                open: false,
                x: 60.0,
                y: 60.0,
                width: 420.0,
                height: 460.0,
                maximized: false,
            },
            tuning: MarblesWindowState {
                open: false,
                x: 500.0,
                y: 60.0,
                width: 360.0,
                height: 400.0,
                maximized: false,
            },
            performance: MarblesWindowState {
                open: false,
                x: 60.0,
                y: 540.0,
                width: 360.0,
                height: 160.0,
                maximized: false,
            },
        }
    }
}

pub struct MarblesWindowLayoutHandles {
    diagnostics_visible: Rc<Cell<bool>>,
    diagnostics_pos: Rc<Cell<Rect>>,
    diagnostics_maximized: Rc<Cell<bool>>,
    tuning_visible: Rc<Cell<bool>>,
    tuning_pos: Rc<Cell<Rect>>,
    tuning_maximized: Rc<Cell<bool>>,
    performance_visible: Rc<Cell<bool>>,
    performance_pos: Rc<Cell<Rect>>,
    performance_maximized: Rc<Cell<bool>>,
}

impl MarblesWindowLayoutHandles {
    pub fn current_state(&self) -> MarblesUiState {
        MarblesUiState {
            diagnostics: state_from_cells(
                &self.diagnostics_visible,
                &self.diagnostics_pos,
                &self.diagnostics_maximized,
            ),
            tuning: state_from_cells(
                &self.tuning_visible,
                &self.tuning_pos,
                &self.tuning_maximized,
            ),
            performance: state_from_cells(
                &self.performance_visible,
                &self.performance_pos,
                &self.performance_maximized,
            ),
        }
    }
}

fn state_from_cells(
    open: &Rc<Cell<bool>>,
    pos: &Rc<Cell<Rect>>,
    maximized: &Rc<Cell<bool>>,
) -> MarblesWindowState {
    let r = pos.get();
    MarblesWindowState {
        open: open.get(),
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
        maximized: maximized.get(),
    }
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

pub fn build_marbles_app(
    phone_url: PhoneUrl,
    saved_ui: Option<MarblesUiState>,
) -> (App, MarblesAppHandles) {
    let transport: Rc<RefCell<Box<dyn Transport>>> =
        Rc::new(RefCell::new(Box::new(NullTransport::new())));
    let model = Rc::new(RefCell::new(GameModel::new(phone_url, transport.clone())));
    let saved_ui = saved_ui.unwrap_or_default();
    {
        let m = model.borrow();
        m.diagnostics_visible.set(saved_ui.diagnostics.open);
        m.tuning_visible.set(saved_ui.tuning.open);
        m.performance_visible.set(saved_ui.performance.open);
    }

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

    let diag_bounds = if saved_ui.diagnostics.is_valid() {
        saved_ui.diagnostics.to_rect()
    } else {
        MarblesUiState::default().diagnostics.to_rect()
    };
    let tuning_bounds = if saved_ui.tuning.is_valid() {
        saved_ui.tuning.to_rect()
    } else {
        MarblesUiState::default().tuning.to_rect()
    };
    let perf_bounds = if saved_ui.performance.is_valid() {
        saved_ui.performance.to_rect()
    } else {
        MarblesUiState::default().performance.to_rect()
    };

    let diag_pos = Rc::new(Cell::new(diag_bounds));
    let diag_maximized = Rc::new(Cell::new(saved_ui.diagnostics.maximized));
    let tuning_pos = Rc::new(Cell::new(tuning_bounds));
    let tuning_maximized = Rc::new(Cell::new(saved_ui.tuning.maximized));
    let perf_pos = Rc::new(Cell::new(perf_bounds));
    let perf_maximized = Rc::new(Cell::new(saved_ui.performance.maximized));

    let diag_widget = DiagnosticsWidget::new(model.clone(), font.clone());
    let diag_window = Window::new("Diagnostics", font.clone(), Box::new(diag_widget))
        .with_bounds(diag_bounds)
        .with_visible_cell(diag_visible.clone())
        .with_position_cell(diag_pos.clone())
        .with_maximized_cell(diag_maximized.clone());

    let tuning_panel = tuning_widget::build_tuning_panel(model.clone(), font.clone());
    let tuning_window = Window::new("Physics tuning", font.clone(), tuning_panel)
        .with_bounds(tuning_bounds)
        .with_visible_cell(tuning_visible.clone())
        .with_position_cell(tuning_pos.clone())
        .with_maximized_cell(tuning_maximized.clone());

    let perf_view = PerformanceView::new(font.clone(), frame_history.clone())
        .with_padding(12.0)
        .with_sparkline_height(64.0)
        .with_history_redraw(true);
    let perf_window = Window::new("Performance", font.clone(), Box::new(perf_view))
        .with_bounds(perf_bounds)
        .with_visible_cell(perf_visible.clone())
        .with_position_cell(perf_pos.clone())
        .with_maximized_cell(perf_maximized.clone());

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
            window_layout: MarblesWindowLayoutHandles {
                diagnostics_visible: diag_visible,
                diagnostics_pos: diag_pos,
                diagnostics_maximized: diag_maximized,
                tuning_visible,
                tuning_pos,
                tuning_maximized,
                performance_visible: perf_visible,
                performance_pos: perf_pos,
                performance_maximized: perf_maximized,
            },
        },
    )
}
