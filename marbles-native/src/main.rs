//! Native shell for the Marbles game.
//!
//! Owns: winit window, wgpu surface init, input forwarding, the tokio
//! runtime that hosts the WebRTC stack + peerjs signaling client.
//!
//! Marbles is one Rust/agg-gui application in `marbles-core`; this shell must
//! stay replaceable glue and must not render separate native/mobile UI or
//! decide gameplay/controller modes.

#![allow(deprecated)] // winit 0.30 EventLoop::run idiom

use std::sync::Arc;
use std::time::Instant;

use agg_gui::{winit_adapter, App, Modifiers, Size};
use demo_wgpu::{begin_frame, WgpuGfxCtx};
use marbles_core::{build_marbles_app, ui::PhoneUrl};
use state::{NativeSavedState, NativeWindowState};
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Event, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes};

mod phone_server;
mod state;
mod webrtc_bridge;

struct Gpu {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    surface: wgpu::Surface<'static>,
    surface_format: wgpu::TextureFormat,
    config: wgpu::SurfaceConfiguration,
}

impl Gpu {
    fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let mut instance_desc = wgpu::InstanceDescriptor::new_without_display_handle();
        instance_desc.backends = wgpu::Backends::PRIMARY;
        let instance = wgpu::Instance::new(instance_desc);
        let surface = instance
            .create_surface(window.clone())
            .expect("create wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("request wgpu adapter");

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("marbles-native-wgpu"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: wgpu::ExperimentalFeatures::default(),
            trace: wgpu::Trace::Off,
        }))
        .expect("request wgpu device");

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
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        Self {
            device: Arc::new(device),
            queue: Arc::new(queue),
            surface,
            surface_format,
            config,
        }
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("create event loop");

    let saved_text = state::load_state_text();
    let saved_state = saved_text
        .as_deref()
        .and_then(NativeSavedState::deserialize)
        .unwrap_or_default();
    let start_w = saved_state.window.inner_width.max(320);
    let start_h = saved_state.window.inner_height.max(240);

    let window_attributes = WindowAttributes::default()
        .with_title("Marbles")
        .with_inner_size(LogicalSize::new(start_w, start_h))
        .with_maximized(saved_state.window.maximized)
        .with_visible(false);
    let window = Arc::new(
        event_loop
            .create_window(window_attributes)
            .expect("create window"),
    );
    if let Some(pos) = clamped_saved_position(&window, &saved_state.window) {
        window.set_outer_position(pos);
    }
    agg_gui::set_device_scale(window.scale_factor());

    let mut gpu = Gpu::new(window.clone());

    // Tokio runtime hosts the local HTTP phone server + the WebRTC
    // signaling client. Built before the event loop so we can resolve the
    // LAN-reachable phone URL synchronously and pass it to the QR.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let phone_server = runtime
        .block_on(phone_server::start())
        .expect("start phone server");
    eprintln!("Marbles phone URL: {}", phone_server.url);

    let (mut app, handles) = build_marbles_app(
        PhoneUrl(phone_server.url.clone()),
        Some(saved_state.ui.clone()),
    );

    let peer_id = handles.model.borrow().peer_id.clone();
    eprintln!("Marbles peer id: {peer_id}");
    eprintln!("Scan: {}?peer={peer_id}", phone_server.url);
    let _bridge = webrtc_bridge::spawn_on(&runtime, peer_id, handles.transport.clone());
    let _runtime_guard = runtime; // keep alive for the duration of the event loop

    let mut wgpu_ctx = WgpuGfxCtx::new(
        Arc::clone(&gpu.device),
        Arc::clone(&gpu.queue),
        gpu.surface_format,
        gpu.config.width as f32,
        gpu.config.height as f32,
    );

    let mut win_w = window.inner_size().width.max(1);
    let mut win_h = window.inner_size().height.max(1);
    let mut cursor_x = 0.0_f64;
    let mut cursor_y = 0.0_f64;
    let mut current_mods = Modifiers::default();
    let mut layout_key: Option<(u32, u32, u64, u64)> = None;
    let mut last_windowed_w = start_w;
    let mut last_windowed_h = start_h;
    let mut last_outer_pos = window
        .outer_position()
        .ok()
        .or_else(|| saved_outer_position(&saved_state.window));
    let mut window_maximized = window.is_maximized();
    let mut mouse_buttons_down = 0_u32;
    let mut auto_save = agg_gui::persistence::AutoSave::new();
    let mut last_connected = handles.model.borrow().transport.borrow().is_connected();
    if let Some(text) = saved_text {
        auto_save.seed(text);
    }
    window.set_visible(true);

    event_loop
        .run(move |event, elwt| match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let state = current_saved_state(
                    &handles,
                    (last_windowed_w, last_windowed_h),
                    last_outer_pos,
                    window_maximized,
                );
                state::save_state_text(&state.serialize());
                elwt.exit();
            }

            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } if size.width > 0 && size.height > 0 => {
                win_w = size.width;
                win_h = size.height;
                gpu.resize(win_w, win_h);
                window_maximized = window.is_maximized();
                if !window_maximized {
                    last_windowed_w = win_w;
                    last_windowed_h = win_h;
                }
                window.request_redraw();
            }

            Event::WindowEvent {
                event: WindowEvent::Moved(pos),
                ..
            } => {
                if !window.is_maximized() {
                    last_outer_pos = Some(pos);
                }
            }

            Event::WindowEvent {
                event: WindowEvent::ScaleFactorChanged { scale_factor, .. },
                ..
            } => {
                agg_gui::set_device_scale(scale_factor);
                window.request_redraw();
            }

            Event::WindowEvent {
                event: WindowEvent::CursorMoved { position, .. },
                ..
            } => {
                cursor_x = position.x;
                cursor_y = position.y;
                app.on_mouse_move(cursor_x, cursor_y);
            }

            Event::WindowEvent {
                event: WindowEvent::ModifiersChanged(mods_state),
                ..
            } => {
                current_mods = winit_adapter::modifiers(mods_state.state());
            }

            Event::WindowEvent {
                event: WindowEvent::MouseInput { state, button, .. },
                ..
            } => {
                let btn = winit_adapter::mouse_button(button);
                match state {
                    ElementState::Pressed => {
                        mouse_buttons_down = mouse_buttons_down.saturating_add(1);
                        app.on_mouse_down(cursor_x, cursor_y, btn, current_mods);
                    }
                    ElementState::Released => {
                        mouse_buttons_down = mouse_buttons_down.saturating_sub(1);
                        app.on_mouse_up(cursor_x, cursor_y, btn, current_mods);
                    }
                }
            }

            Event::WindowEvent {
                event:
                    WindowEvent::MouseWheel {
                        delta: MouseScrollDelta::LineDelta(dx, dy),
                        ..
                    },
                ..
            } => {
                app.on_mouse_wheel_xy_mods(cursor_x, cursor_y, dx as f64, dy as f64, current_mods);
            }

            Event::WindowEvent {
                event:
                    WindowEvent::KeyboardInput {
                        event: key_event, ..
                    },
                ..
            } => {
                let Some(key) = winit_adapter::key_event(&key_event, current_mods) else {
                    return;
                };
                match key_event.state {
                    ElementState::Pressed => {
                        app.on_key_down(key, current_mods);
                    }
                    ElementState::Released => {
                        app.on_key_up(key, current_mods);
                    }
                }
            }

            Event::WindowEvent {
                event: WindowEvent::RedrawRequested,
                ..
            } => {
                paint_frame(
                    &gpu,
                    &mut wgpu_ctx,
                    &mut app,
                    win_w,
                    win_h,
                    &handles.frame_history,
                    &mut layout_key,
                );
            }

            Event::AboutToWait => {
                auto_save.tick(
                    mouse_buttons_down == 0,
                    || {
                        current_saved_state(
                            &handles,
                            (last_windowed_w, last_windowed_h),
                            last_outer_pos,
                            window_maximized,
                        )
                        .serialize()
                    },
                    state::save_state_text,
                );
                let connected = handles.model.borrow().transport.borrow().is_connected();
                let connection_changed = connected != last_connected;
                last_connected = connected;
                if connected || connection_changed || app.wants_draw() {
                    window.request_redraw();
                    elwt.set_control_flow(ControlFlow::Poll);
                } else if let Some(t) = app.next_draw_deadline() {
                    elwt.set_control_flow(ControlFlow::WaitUntil(t));
                } else {
                    elwt.set_control_flow(ControlFlow::Wait);
                }
            }

            _ => {}
        })
        .expect("event loop");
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

fn rects_overlap(ax: i32, ay: i32, aw: i32, ah: i32, bx: i32, by: i32, bw: i32, bh: i32) -> bool {
    ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by
}

fn current_saved_state(
    handles: &marbles_core::ui::MarblesAppHandles,
    last_windowed: (u32, u32),
    last_outer_pos: Option<PhysicalPosition<i32>>,
    window_maximized: bool,
) -> NativeSavedState {
    NativeSavedState {
        window: NativeWindowState {
            inner_width: last_windowed.0,
            inner_height: last_windowed.1,
            outer_x: last_outer_pos.map(|p| p.x),
            outer_y: last_outer_pos.map(|p| p.y),
            maximized: window_maximized,
        },
        ui: handles.window_layout.current_state(),
    }
}

fn paint_frame(
    gpu: &Gpu,
    ctx: &mut WgpuGfxCtx,
    app: &mut App,
    win_w: u32,
    win_h: u32,
    frame_history: &agg_gui::SharedFrameHistory,
    layout_key: &mut Option<(u32, u32, u64, u64)>,
) {
    if win_w == 0 || win_h == 0 {
        return;
    }
    let frame = match gpu.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
        _ => return,
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let render_start = Instant::now();
    ctx.set_surface_texture(frame.texture.clone());
    ctx.reset(win_w as f32, win_h as f32);
    begin_frame(ctx, view);
    let next_layout_key = (
        win_w,
        win_h,
        agg_gui::device_scale().to_bits(),
        agg_gui::animation::invalidation_epoch(),
    );
    if *layout_key != Some(next_layout_key) {
        app.layout(Size::new(win_w as f64, win_h as f64));
        *layout_key = Some(next_layout_key);
    }
    app.paint(ctx);
    ctx.end_frame();
    let render_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    frame.present();
    frame_history.borrow_mut().push(render_ms as f32);
}
