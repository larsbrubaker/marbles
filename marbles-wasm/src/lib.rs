#![cfg(target_arch = "wasm32")]
//! WASM shell for Marbles: browser canvas + wgpu/WebGL + WebRTC bridge.
//!
//! Owns: canvas, browser input forwarding, the wasm-bindgen surface that
//! the TypeScript shell uses to plumb peerjs messages into the game.
//!
//! Marbles is one Rust/agg-gui application in `marbles-core`; this shell must
//! stay replaceable glue and must not render separate mobile/desktop UI or
//! decide gameplay/controller modes.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::Mutex;

use agg_gui::{App, Modifiers, MouseButton, SharedFrameHistory};
use agg_gui_wgpu::WgpuGfxCtx;
use marbles_core::build_marbles_app;
use marbles_core::net::protocol::PeerMsg;
use marbles_core::net::transport::QueuedTransport;
use marbles_core::ui::{MarblesAppHandles, PhoneUrl};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Phone-controller page URL the QR encodes. Served from the same Pages
/// origin as the game; relative path keeps both dev (Vite) and production
/// (GitHub Pages) builds working.
const PHONE_PAGE: &str = "phone.html";

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static HANDLES: RefCell<Option<MarblesAppHandles>> = const { RefCell::new(None) };
    static MSG_QUEUE: RefCell<Option<Arc<Mutex<Vec<PeerMsg>>>>> = const { RefCell::new(None) };
    static CONNECTED: RefCell<Option<Arc<Mutex<bool>>>> = const { RefCell::new(None) };
    static WGPU_INIT: RefCell<Option<WgpuInit>> = const { RefCell::new(None) };
    static WGPU_CTX: RefCell<Option<WgpuGfxCtx>> = const { RefCell::new(None) };
    static NEEDS_DRAW: Cell<bool> = const { Cell::new(true) };
    static FRAME_HISTORY: RefCell<Option<SharedFrameHistory>> = const { RefCell::new(None) };
    static LAYOUT_KEY: Cell<Option<(u32, u32, u64, u64)>> = const { Cell::new(None) };
}

struct WgpuInit {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    surface: wgpu::Surface<'static>,
    surface_format: wgpu::TextureFormat,
    config: wgpu::SurfaceConfiguration,
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    ensure_app();
    wasm_bindgen_futures::spawn_local(async {
        match init_wgpu_async().await {
            Ok(init) => WGPU_INIT.with(|c| *c.borrow_mut() = Some(init)),
            Err(err) => {
                web_sys::console::error_1(&JsValue::from_str(&format!("wgpu init failed: {err}")));
            }
        }
        mark_dirty();
    });
}

fn ensure_app() {
    APP.with(|cell| {
        if cell.borrow().is_some() {
            return;
        }
        let phone_url = derive_phone_url();
        let (app, handles) = build_marbles_app(PhoneUrl(phone_url), None);

        let queue: Arc<Mutex<Vec<PeerMsg>>> = Arc::new(Mutex::new(Vec::new()));
        let connected: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));
        let peer_id = handles.model.borrow().peer_id.clone();
        *handles.transport.borrow_mut() = Box::new(QueuedTransport::new(
            queue.clone(),
            connected.clone(),
            peer_id,
        ));
        MSG_QUEUE.with(|m| *m.borrow_mut() = Some(queue));
        CONNECTED.with(|c| *c.borrow_mut() = Some(connected));

        FRAME_HISTORY.with(|h| *h.borrow_mut() = Some(handles.frame_history.clone()));
        *cell.borrow_mut() = Some(app);
        HANDLES.with(|h| *h.borrow_mut() = Some(handles));
    });
}

/// Build the phone page URL based on the current document location, so the
/// QR uses `https://<host>/phone.html` whether on GitHub Pages, localhost
/// dev, or anywhere else.
fn derive_phone_url() -> String {
    let Some(window) = web_sys::window() else {
        return PHONE_PAGE.to_string();
    };
    let location = window.location();
    let origin = location.origin().unwrap_or_default();
    let pathname = location.pathname().unwrap_or_default();
    let base_path = match pathname.rsplit_once('/') {
        Some((prefix, _)) => prefix.to_string(),
        None => String::new(),
    };
    format!("{origin}{base_path}/{PHONE_PAGE}")
}

#[derive(Debug)]
struct WebDisplay;

impl wgpu::rwh::HasDisplayHandle for WebDisplay {
    fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
        Ok(wgpu::rwh::DisplayHandle::web())
    }
}

async fn init_wgpu_async() -> Result<WgpuInit, String> {
    let document = web_sys::window()
        .ok_or("no global window")?
        .document()
        .ok_or("no document")?;
    let canvas = document
        .get_element_by_id("marbles-canvas")
        .ok_or("#marbles-canvas element not found")?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .map_err(|_| "#marbles-canvas is not a canvas")?;

    let mut instance_desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(WebDisplay));
    instance_desc.backends = wgpu::Backends::GL;
    let instance = wgpu::Instance::new(instance_desc);
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|err| format!("create_surface: {err:?}"))?;

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .map_err(|err| format!("request_adapter: {err:?}"))?;

    let adapter_limits = adapter.limits();
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("marbles-wasm-wgpu"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                .using_resolution(adapter_limits),
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: wgpu::ExperimentalFeatures::default(),
            trace: wgpu::Trace::Off,
        })
        .await
        .map_err(|err| format!("request_device: {err:?}"))?;

    let caps = surface.get_capabilities(&adapter);
    let surface_format = caps
        .formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .unwrap_or(caps.formats[0]);

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: canvas.width().max(1),
        height: canvas.height().max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
    };
    surface.configure(&device, &config);

    Ok(WgpuInit {
        device: Arc::new(device),
        queue: Arc::new(queue),
        surface,
        surface_format,
        config,
    })
}

fn ensure_wgpu_ctx(width: f32, height: f32) {
    WGPU_CTX.with(|ctx_cell| {
        if ctx_cell.borrow().is_some() {
            return;
        }
        WGPU_INIT.with(|init_cell| {
            let init = init_cell.borrow();
            let Some(init) = init.as_ref() else {
                return;
            };
            *ctx_cell.borrow_mut() = Some(WgpuGfxCtx::new(
                Arc::clone(&init.device),
                Arc::clone(&init.queue),
                init.surface_format,
                width,
                height,
            ));
        });
    });
}

fn resize_surface_if_needed(width: u32, height: u32) {
    if width == 0 || height == 0 {
        return;
    }
    WGPU_INIT.with(|cell| {
        let mut init = cell.borrow_mut();
        let Some(init) = init.as_mut() else {
            return;
        };
        if init.config.width != width || init.config.height != height {
            init.config.width = width;
            init.config.height = height;
            init.surface.configure(&init.device, &init.config);
        }
    });
}

// ──────────────────────────────────────────────────────────────────────────
// wasm-bindgen exports for the TypeScript shell
// ──────────────────────────────────────────────────────────────────────────

#[wasm_bindgen]
pub fn render(width: u32, height: u32, _frame_ms: f64) {
    if !WGPU_INIT.with(|cell| cell.borrow().is_some()) {
        return;
    }
    ensure_app();
    ensure_wgpu_ctx(width as f32, height as f32);
    resize_surface_if_needed(width, height);

    let frame = WGPU_INIT.with(|cell| {
        let init = cell.borrow();
        let init = init.as_ref()?;
        match init.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
            _ => None,
        }
    });
    let Some(frame) = frame else {
        return;
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());

    let render_start = web_time::Instant::now();
    WGPU_CTX.with(|ctx_cell| {
        let mut ctx = ctx_cell.borrow_mut();
        let Some(ctx) = ctx.as_mut() else {
            return;
        };
        ctx.set_surface_texture(frame.texture.clone());
        ctx.reset(width as f32, height as f32);
        ctx.begin_frame(view);
        APP.with(|app_cell| {
            let mut app = app_cell.borrow_mut();
            if let Some(app) = app.as_mut() {
                let next_layout_key = (
                    width,
                    height,
                    agg_gui::device_scale().to_bits(),
                    agg_gui::animation::invalidation_epoch(),
                );
                let needs_layout = LAYOUT_KEY.with(|last| last.get() != Some(next_layout_key));
                if needs_layout {
                    app.layout(agg_gui::Size::new(width as f64, height as f64));
                    LAYOUT_KEY.with(|last| last.set(Some(next_layout_key)));
                }
                app.paint(ctx);
            }
        });
        ctx.end_frame();
    });
    NEEDS_DRAW.with(|cell| cell.set(false));
    let render_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    // Present through the ctx so the stashed surface texture (and any
    // un-consumed frame view) is released first — a back-buffer handle
    // outliving present() breaks DX12 swap-chain resizes. See
    // `WgpuGfxCtx::present`.
    WGPU_CTX.with(|ctx_cell| match ctx_cell.borrow_mut().as_mut() {
        Some(ctx) => ctx.present(frame),
        None => frame.present(),
    });
    FRAME_HISTORY.with(|cell| {
        if let Some(h) = cell.borrow().as_ref() {
            h.borrow_mut().push(render_ms as f32);
        }
    });
}

#[wasm_bindgen]
pub fn set_device_pixel_ratio(dpr: f64) {
    agg_gui::set_device_scale(dpr.max(0.5));
    mark_dirty();
}

/// Returns the short peer ID the QR encodes. JS uses this to register the
/// game-side peerjs connection under the matching name.
#[wasm_bindgen]
pub fn peer_id() -> String {
    ensure_app();
    HANDLES.with(|h| {
        h.borrow()
            .as_ref()
            .map(|h| h.model.borrow().peer_id.clone())
            .unwrap_or_default()
    })
}

/// JS calls this with the JSON payload of every WebRTC data-channel
/// message received from the phone.
#[wasm_bindgen]
pub fn push_peer_msg(json: String) {
    let Some(msg) = PeerMsg::from_json(&json) else {
        web_sys::console::warn_1(&JsValue::from_str(&format!(
            "marbles-wasm: discarded malformed peer message: {json}"
        )));
        return;
    };
    MSG_QUEUE.with(|c| {
        if let Some(q) = c.borrow().as_ref() {
            if let Ok(mut q) = q.lock() {
                q.push(msg);
            }
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn set_phone_connected(yes: bool) {
    CONNECTED.with(|c| {
        if let Some(flag) = c.borrow().as_ref() {
            if let Ok(mut f) = flag.lock() {
                *f = yes;
            }
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn on_mouse_move(x: f64, y: f64) {
    ensure_app();
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.on_mouse_move(x, y);
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn on_mouse_down(x: f64, y: f64, button: u8) {
    ensure_app();
    let btn = mouse_button(button);
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.on_mouse_down(x, y, btn, Modifiers::default());
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn on_mouse_up(x: f64, y: f64, button: u8) {
    ensure_app();
    let btn = mouse_button(button);
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.on_mouse_up(x, y, btn, Modifiers::default());
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn on_mouse_leave() {
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.on_mouse_leave();
        }
    });
    mark_dirty();
}

#[wasm_bindgen]
pub fn needs_draw() -> bool {
    let dirty = NEEDS_DRAW.with(|cell| cell.get());
    let connected = CONNECTED.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|flag| flag.lock().ok().map(|flag| *flag))
            .unwrap_or(false)
    });
    let app_wants_draw = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|app| app.wants_draw())
            .unwrap_or(false)
    });
    dirty || connected || app_wants_draw
}

fn mouse_button(button: u8) -> MouseButton {
    match button {
        0 => MouseButton::Left,
        1 => MouseButton::Middle,
        2 => MouseButton::Right,
        other => MouseButton::Other(other),
    }
}

fn mark_dirty() {
    NEEDS_DRAW.with(|cell| cell.set(true));
}
