//! Native shell for the Marbles game.
//!
//! The window, event loop, wgpu present, input forwarding and window-size
//! persistence are all `agg-gui-shell`'s; what stays here is the app-specific
//! glue threaded through [`MarblesHost`]: the tokio runtime hosting the WebRTC
//! stack + peerjs signaling client, the combined window/UI saved-state file,
//! window *position* restore (the shell persists size/maximized only), and the
//! connected-phone → continuous-redraw policy.
//!
//! Marbles is one Rust/agg-gui application in `marbles-core`; this shell must
//! stay replaceable glue and must not render separate native/mobile UI or
//! decide gameplay/controller modes.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::App;
use agg_gui_shell::winit::dpi::PhysicalPosition;
use agg_gui_shell::winit::window::Window;
use agg_gui_shell::{
    Frame, RedrawPolicy, SavedBounds, ShellConfig, ShellControl, ShellError, ShellHost,
    WindowBoundsStore,
};
use marbles_core::ui::MarblesAppHandles;
use marbles_core::{build_marbles_app, ui::PhoneUrl};
use state::{NativeSavedState, NativeWindowState};

mod phone_server;
mod state;
mod webrtc_bridge;

/// Window bounds inside Marbles' own saved-state file.
///
/// `save` only records the bounds; the file itself is written by the host's
/// `AutoSave` tick (and by `on_exit`), which serializes the window state
/// together with the UI window layout. Splitting the write would mean two
/// writers racing for one file.
struct StateFileBounds {
    latest: Rc<Cell<Option<SavedBounds>>>,
}

impl WindowBoundsStore for StateFileBounds {
    fn load(&self) -> Option<SavedBounds> {
        let saved = NativeSavedState::deserialize(&state::load_state_text()?)?;
        Some(SavedBounds {
            width: saved.window.inner_width,
            height: saved.window.inner_height,
            maximized: saved.window.maximized,
        })
    }

    fn save(&self, bounds: SavedBounds) {
        self.latest.set(Some(bounds));
    }
}

fn main() -> Result<(), ShellError> {
    let saved_text = state::load_state_text();
    let saved_state = saved_text
        .as_deref()
        .and_then(NativeSavedState::deserialize)
        .unwrap_or_default();

    // Tokio runtime hosts the local HTTP phone server + the WebRTC
    // signaling client. Built before the shell runs so we can resolve the
    // LAN-reachable phone URL synchronously and pass it to the QR. Lives in
    // `main` (not the host) so it outlives the event loop.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let phone_server = runtime
        .block_on(phone_server::start())
        .expect("start phone server");
    eprintln!("Marbles phone URL: {}", phone_server.url);

    // Handoff cell: the shell reports bounds changes into it through
    // `StateFileBounds`, and the host serializes them into the state file.
    let bounds = Rc::new(Cell::new(None::<SavedBounds>));
    let config = ShellConfig::new("Marbles")
        // First-launch default, matching `NativeWindowState::default()`.
        .with_logical_size(900.0, 700.0)
        .with_device_label("marbles-native-wgpu")
        .with_bounds_store(StateFileBounds {
            latest: Rc::clone(&bounds),
        });

    agg_gui_shell::run(config, |init| {
        // The shell restored size + maximized; the outer *position* is ours.
        // The window is still hidden here, so the move is invisible.
        if let Some(pos) = clamped_saved_position(init.window(), &saved_state.window) {
            init.window().set_outer_position(pos);
        }

        let (app, handles) = build_marbles_app(
            PhoneUrl(phone_server.url.clone()),
            Some(saved_state.ui.clone()),
        );

        let peer_id = handles.model.borrow().peer_id.clone();
        eprintln!("Marbles peer id: {peer_id}");
        eprintln!("Scan: {}?peer={peer_id}", phone_server.url);
        let bridge = webrtc_bridge::spawn_on(&runtime, peer_id, handles.transport.clone());

        // Seed the handoff cell so a session that never resizes still writes
        // its restored (or first-launch) bounds back, not defaults.
        if bounds.get().is_none() {
            let (w, h) = init.size();
            bounds.set(Some(init.restored_bounds().unwrap_or(SavedBounds {
                width: w,
                height: h,
                maximized: init.window().is_maximized(),
            })));
        }

        let mut auto_save = agg_gui::persistence::AutoSave::new();
        if let Some(text) = saved_text.clone() {
            auto_save.seed(text);
        }
        let last_connected = handles.model.borrow().transport.borrow().is_connected();

        let host = MarblesHost {
            window: Arc::clone(init.window()),
            last_outer_pos: init.window().outer_position().ok(),
            handles,
            bounds: Rc::clone(&bounds),
            auto_save,
            last_connected,
            _bridge: bridge,
        };
        Ok((app, host))
    })
}

/// Per-frame and per-idle plumbing for the native Marbles shell — everything
/// `agg-gui-shell` does not own.
struct MarblesHost {
    window: Arc<Window>,
    /// Last outer position seen while not maximized — what the state file
    /// records, so a maximized session still restores to its windowed spot.
    last_outer_pos: Option<PhysicalPosition<i32>>,
    handles: MarblesAppHandles,
    /// Last bounds the shell handed to [`StateFileBounds`].
    bounds: Rc<Cell<Option<SavedBounds>>>,
    auto_save: agg_gui::persistence::AutoSave,
    /// Edge detector for the phone transport: a connection change forces one
    /// redraw so the QR/status UI updates even while the loop is reactive.
    last_connected: bool,
    /// Held for the process lifetime: owns the detached signaling tasks.
    _bridge: webrtc_bridge::BridgeHandle,
}

impl ShellHost for MarblesHost {
    fn on_frame(&mut self, _app: &mut App, frame: &Frame) {
        self.handles
            .frame_history
            .borrow_mut()
            .push(frame.duration.as_secs_f32() * 1000.0);
    }

    fn on_idle(&mut self, _app: &mut App, control: &mut ShellControl<'_>) {
        // Track the outer position (the shell only persists size/maximized).
        // Ignored while maximized: that reports the work-area origin, which
        // must not be restored as the windowed position.
        if !self.window.is_maximized() {
            if let Ok(pos) = self.window.outer_position() {
                self.last_outer_pos = Some(pos);
            }
        }

        // Diff serialized state against the last-saved blob and write only on
        // change, gated on no button held so a drag/resize doesn't hammer the
        // disk. Destructured so the closure doesn't re-borrow `self`.
        let MarblesHost {
            auto_save,
            handles,
            bounds,
            last_outer_pos,
            ..
        } = self;
        auto_save.tick(
            control.pointer_idle(),
            || current_saved_state(handles, bounds.get(), *last_outer_pos).serialize(),
            state::save_state_text,
        );

        // While a phone is connected, incoming tilt frames arrive on tokio
        // threads and must drive repaints: run continuously. A connection
        // *change* forces one redraw so the status UI updates immediately.
        let connected = self
            .handles
            .model
            .borrow()
            .transport
            .borrow()
            .is_connected();
        if connected != self.last_connected {
            self.last_connected = connected;
            agg_gui::animation::request_draw();
        }
        control.set_redraw_policy(if connected {
            RedrawPolicy::Continuous
        } else {
            RedrawPolicy::Reactive
        });
    }

    fn on_exit(&mut self, _app: &mut App) {
        let state = current_saved_state(&self.handles, self.bounds.get(), self.last_outer_pos);
        state::save_state_text(&state.serialize());
    }
}

fn current_saved_state(
    handles: &MarblesAppHandles,
    bounds: Option<SavedBounds>,
    last_outer_pos: Option<PhysicalPosition<i32>>,
) -> NativeSavedState {
    let defaults = NativeWindowState::default();
    NativeSavedState {
        window: NativeWindowState {
            inner_width: bounds.map(|b| b.width).unwrap_or(defaults.inner_width),
            inner_height: bounds.map(|b| b.height).unwrap_or(defaults.inner_height),
            outer_x: last_outer_pos.map(|p| p.x),
            outer_y: last_outer_pos.map(|p| p.y),
            maximized: bounds.map(|b| b.maximized).unwrap_or(false),
        },
        ui: handles.window_layout.current_state(),
    }
}

fn saved_outer_position(window: &NativeWindowState) -> Option<PhysicalPosition<i32>> {
    Some(PhysicalPosition::new(window.outer_x?, window.outer_y?))
}

fn clamped_saved_position(
    window: &Window,
    saved: &NativeWindowState,
) -> Option<PhysicalPosition<i32>> {
    let mut pos = saved_outer_position(saved)?;
    let width = saved.inner_width.max(320) as i32;
    let height = saved.inner_height.max(240) as i32;
    let monitors: Vec<_> = window.available_monitors().collect();
    if monitors.is_empty() {
        return Some(pos);
    }
    let is_visible = monitors.iter().any(|m| {
        let m_pos = m.position();
        let m_size = m.size();
        rects_overlap(
            pos.x,
            pos.y,
            width,
            height,
            m_pos.x,
            m_pos.y,
            m_size.width as i32,
            m_size.height as i32,
        )
    });
    if is_visible {
        return Some(pos);
    }

    if let Some(m) = monitors.first() {
        let m_pos = m.position();
        let m_size = m.size();
        pos.x = pos
            .x
            .clamp(m_pos.x, m_pos.x + (m_size.width as i32 - width).max(0));
        pos.y = pos
            .y
            .clamp(m_pos.y, m_pos.y + (m_size.height as i32 - height).max(0));
        if !rects_overlap(
            pos.x,
            pos.y,
            width,
            height,
            m_pos.x,
            m_pos.y,
            m_size.width as i32,
            m_size.height as i32,
        ) {
            pos = m_pos;
        }
    }
    Some(pos)
}

#[allow(clippy::too_many_arguments)] // two rects as loose x/y/w/h, matching the winit geometry calls
fn rects_overlap(ax: i32, ay: i32, aw: i32, ah: i32, bx: i32, by: i32, bw: i32, bh: i32) -> bool {
    ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by
}
