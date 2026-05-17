//! Root widget for Marbles.
//!
//! Owns the per-frame loop: advance `FixedTimestep`, drain the WebRTC
//! transport, step rapier3d, then paint the scene.
//!
//! The 3D scene is currently rendered as a top-down 2D projection via
//! agg-gui's `DrawCtx` so the prototype compiles on day one with no wgpu
//! viewport plumbing. Replacing this with a wgpu-rendered widget-owned
//! texture (with SSAA) is the next step — see the plan file. The phone
//! tilt physics is identical either way; this is purely a rendering swap.

use std::sync::Arc;

use agg_gui::color::Color;
use agg_gui::draw_ctx::DrawCtx;
use agg_gui::geometry::Size;
use agg_gui::text::Font;
use agg_gui::timestep::FIXED_DT;
use agg_gui::widgets::Label;
use agg_gui::{Event, EventResult, Rect, Widget};
use web_time::Instant;

use crate::net::protocol::PeerMsg;
use crate::ui::game_model::SharedModel;
use crate::ui::qr_widget::QrWidget;

/// Indices into `children`. Painted in this order — later children land on
/// top of earlier ones, and hit tests resolve in reverse. Windows occupy
/// the tail of the list (`WINDOWS_FIRST_IDX..children.len()`) so they
/// paint on top of the playfield + HUD and own pointer priority.
const QR_CHILD_IDX: usize = 0;
const STATUS_LABEL_IDX: usize = 1;
const MENU_CHILD_IDX: usize = 2;
const WINDOWS_FIRST_IDX: usize = 3;

/// Pixel height of the top menu bar strip.
const MENU_BAR_HEIGHT: f64 = 28.0;

pub struct MarblesWidget {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    model: SharedModel,
    /// Re-used buffer for draining transport — avoids re-allocating each frame.
    msg_buf: Vec<PeerMsg>,
    /// Shared with the QR child so we can hide it once the phone connects.
    qr_visible: std::rc::Rc<std::cell::Cell<bool>>,
}

impl MarblesWidget {
    pub fn new(
        model: SharedModel,
        font: Arc<Font>,
        menu_bar: Box<dyn Widget>,
        windows: Vec<Box<dyn Widget>>,
    ) -> Self {
        let qr_text = model.borrow().phone_url_with_peer();
        let qr_visible = std::rc::Rc::new(std::cell::Cell::new(true));
        let status_label = Label::new("Waiting for phone…", font)
            .with_font_size(13.0)
            .with_color(Color::from_rgb8(255, 255, 255));
        let mut children: Vec<Box<dyn Widget>> = vec![
            Box::new(QrWidget::new(qr_text, qr_visible.clone())),
            Box::new(status_label),
            menu_bar,
        ];
        children.extend(windows);
        Self {
            bounds: Rect::new(0.0, 0.0, 800.0, 600.0),
            children,
            model,
            msg_buf: Vec::new(),
            qr_visible,
        }
    }

    fn sync_qr_visibility(&self) {
        let show = !self.model.borrow().transport.borrow().is_connected();
        self.qr_visible.set(show);
    }

    fn position_children(&mut self) {
        let w = self.bounds.width;
        let h = self.bounds.height;
        let qr_size = 180.0_f64.min(w * 0.25).min(h * 0.35);
        let pad = 16.0;
        // QR upper-right, but offset down by the menu bar so they don't overlap.
        let qr_rect = Rect::new(
            w - qr_size - pad,
            h - qr_size - pad - MENU_BAR_HEIGHT,
            qr_size,
            qr_size,
        );
        if let Some(qr) = self.children.get_mut(QR_CHILD_IDX) {
            qr.set_bounds(qr_rect);
            let _ = qr.layout(Size::new(qr_rect.width, qr_rect.height));
        }
        // Status label sits just below the menu bar in the top-left
        // corner of the playfield.
        let status_rect = Rect::new(24.0, h - MENU_BAR_HEIGHT - 26.0, 220.0, 18.0);
        if let Some(status) = self.children.get_mut(STATUS_LABEL_IDX) {
            let _ = status.layout(Size::new(status_rect.width, status_rect.height));
            status.set_bounds(status_rect);
        }
        // Menu bar across the top strip (Y-up: high y).
        let bar_rect = Rect::new(0.0, h - MENU_BAR_HEIGHT, w, MENU_BAR_HEIGHT);
        if let Some(bar) = self.children.get_mut(MENU_CHILD_IDX) {
            bar.set_bounds(bar_rect);
            let _ = bar.layout(Size::new(bar_rect.width, bar_rect.height));
        }
        // Windows manage their own bounds after `with_bounds`; let each
        // run its own layout against the full available space so its
        // drag-to-edge clamps know the canvas size.
        for idx in WINDOWS_FIRST_IDX..self.children.len() {
            if let Some(win) = self.children.get_mut(idx) {
                let _ = win.layout(Size::new(w, h));
            }
        }
    }

    fn step_simulation(&mut self) {
        let mut model = self.model.borrow_mut();
        let now = Instant::now();
        let elapsed = match model.last_paint {
            Some(prev) => (now - prev).as_secs_f32(),
            None => FIXED_DT,
        };
        model.last_paint = Some(now);

        let batch = model.timestep.advance(elapsed);
        for _ in 0..batch.steps {
            // Drain WebRTC messages into the tilt state.
            self.msg_buf.clear();
            {
                let transport = model.transport.clone();
                let mut transport = transport.borrow_mut();
                transport.drain(&mut self.msg_buf);
            }
            for msg in self.msg_buf.drain(..) {
                match msg {
                    PeerMsg::Tilt { ax, ay, az, .. } => {
                        model.tilt.ingest(ax, ay, az);
                        model.record_accel(ax, ay, az);
                    }
                    PeerMsg::Gyro { gx, gy, gz, .. } => {
                        model.record_gyro(gx, gy, gz);
                    }
                    PeerMsg::Hello { .. } | PeerMsg::Bye => {}
                }
            }
            model.tilt.tick(batch.dt);
            // Borrow gymnastics — pull pieces out so the physics step can
            // take &mut self.physics without holding a borrow on tilt.
            let m = &mut *model;
            m.physics.tick(batch.dt, &m.tilt, &m.tuning);
            let ball = m.physics.ball_position();
            m.camera.tick_toward(ball.x, ball.z);
        }
    }

    fn paint_scene_2d(&self, ctx: &mut dyn DrawCtx) {
        let model = self.model.borrow();
        let w = self.bounds.width;
        let h = self.bounds.height;
        let ppm = model.pixels_per_meter as f64;

        // Background — deep blue-grey.
        ctx.set_fill_color(Color::from_rgb8(18, 22, 32));
        ctx.begin_path();
        ctx.rect(0.0, 0.0, w, h);
        ctx.fill();

        // Playfield grid centered on the camera target. Each grid line is
        // every 0.5 m.
        let cam_x = model.camera.target_x as f64;
        let cam_z = model.camera.target_z as f64;
        let half_w = w * 0.5;
        let half_h = h * 0.5;
        let center_x = half_w - cam_x * ppm;
        let center_y = half_h - cam_z * ppm;

        let plane_half_x = model.physics.plane_half_x as f64;
        let plane_half_z = model.physics.plane_half_z as f64;
        let plane_x0 = center_x - plane_half_x * ppm;
        let plane_y0 = center_y - plane_half_z * ppm;
        let plane_w = plane_half_x * ppm * 2.0;
        let plane_h = plane_half_z * ppm * 2.0;

        ctx.set_fill_color(Color::from_rgb8(60, 80, 110));
        ctx.begin_path();
        ctx.rect(plane_x0, plane_y0, plane_w, plane_h);
        ctx.fill();

        // Heightmap tiles — each sub-tile is a quad whose four corners
        // are lifted by their per-corner height (orthographic Y-offset
        // in screen-Y, Y-up). Shared corner storage = no seams.
        //
        // Performance: quantise the averaged height into `BUCKETS` colour
        // buckets and accumulate one path per bucket, filling once. A naïve
        // begin_path / fill per sub-tile cost ~200 ms/frame at the 4096×3072
        // playfield (≈2k visible quads × 7 ctx calls each). Batched, it's
        // ~`BUCKETS` fills total — well under 1 ms.
        let tiles = &model.tiles;
        let stride = tiles.corner_stride();
        let sub_step_m = tiles.tile_size_m as f64 / tiles.sub as f64;
        let sub_step_px = sub_step_m * ppm;
        // Visible-corner index range derived from the viewport rect, in
        // grid coordinates. Centered on the camera.
        let tile_origin_x = center_x - tiles.half_w_m as f64 * ppm;
        let tile_origin_y = center_y - tiles.half_h_m as f64 * ppm;
        let ix0 = (((0.0 - tile_origin_x) / sub_step_px).floor() as i64 - 1).max(0) as usize;
        let iz0 = (((0.0 - tile_origin_y) / sub_step_px).floor() as i64 - 1).max(0) as usize;
        let ix1 = ((((w - tile_origin_x) / sub_step_px).ceil() as i64 + 1).max(0) as usize)
            .min(stride - 1);
        let iz1 = ((((h - tile_origin_y) / sub_step_px).ceil() as i64 + 1).max(0) as usize)
            .min(tiles.rows * tiles.sub);
        let max_h_m = 5.0 / ppm;
        const BUCKETS: usize = 8;
        let mut bucket_has_path = [false; BUCKETS];
        // Two passes: first build one path per bucket, then fill each.
        // We can only have one path open at a time, so collect tile
        // quads grouped by bucket via a small index array.
        let mut bucket_quads: [Vec<[(f64, f64); 4]>; BUCKETS] = Default::default();
        for iz in iz0..iz1 {
            for ix in ix0..ix1 {
                let h00 = tiles.corner_height(ix, iz) as f64;
                let h10 = tiles.corner_height(ix + 1, iz) as f64;
                let h11 = tiles.corner_height(ix + 1, iz + 1) as f64;
                let h01 = tiles.corner_height(ix, iz + 1) as f64;
                let x0 = tile_origin_x + ix as f64 * sub_step_px;
                let x1 = x0 + sub_step_px;
                let y0 = tile_origin_y + iz as f64 * sub_step_px;
                let y1 = y0 + sub_step_px;
                let p00 = (x0, y0 + h00 * ppm);
                let p10 = (x1, y0 + h10 * ppm);
                let p11 = (x1, y1 + h11 * ppm);
                let p01 = (x0, y1 + h01 * ppm);
                let avg_h = (h00 + h10 + h11 + h01) * 0.25;
                let t = (avg_h / max_h_m).clamp(0.0, 1.0);
                let bucket = ((t * (BUCKETS as f64 - 1.0)).round() as usize).min(BUCKETS - 1);
                bucket_quads[bucket].push([p00, p10, p11, p01]);
                bucket_has_path[bucket] = true;
            }
        }
        for bucket in 0..BUCKETS {
            if !bucket_has_path[bucket] {
                continue;
            }
            let t = bucket as f64 / (BUCKETS - 1) as f64;
            let r = lerp_u8(60, 110, t);
            let g = lerp_u8(80, 130, t);
            let b = lerp_u8(110, 150, t);
            ctx.set_fill_color(Color::from_rgb8(r, g, b));
            ctx.begin_path();
            for quad in &bucket_quads[bucket] {
                ctx.move_to(quad[0].0, quad[0].1);
                ctx.line_to(quad[1].0, quad[1].1);
                ctx.line_to(quad[2].0, quad[2].1);
                ctx.line_to(quad[3].0, quad[3].1);
                ctx.line_to(quad[0].0, quad[0].1);
            }
            ctx.fill();
        }

        // Parent-tile boundaries on top for readability — strokes only
        // every `sub` sub-tiles.
        ctx.set_stroke_color(Color::from_rgba8(255, 255, 255, 36));
        ctx.set_line_width(1.0);
        ctx.begin_path();
        let parent_step_px = tiles.tile_size_m as f64 * ppm;
        let mut gx = tile_origin_x;
        while gx <= tile_origin_x + tiles.cols as f64 * parent_step_px + 0.001 {
            if gx >= 0.0 && gx <= w {
                ctx.move_to(gx, plane_y0.max(0.0));
                ctx.line_to(gx, (plane_y0 + plane_h).min(h));
            }
            gx += parent_step_px;
        }
        let mut gy = tile_origin_y;
        while gy <= tile_origin_y + tiles.rows as f64 * parent_step_px + 0.001 {
            if gy >= 0.0 && gy <= h {
                ctx.move_to(plane_x0.max(0.0), gy);
                ctx.line_to((plane_x0 + plane_w).min(w), gy);
            }
            gy += parent_step_px;
        }
        ctx.stroke();

        // The marble itself.
        let ball = model.physics.ball_position();
        let bx = center_x + ball.x as f64 * ppm;
        let by = center_y + ball.z as f64 * ppm;
        let r = (crate::game::physics::BALL_RADIUS as f64) * ppm;

        // Soft drop shadow underneath.
        ctx.set_fill_color(Color::from_rgba8(0, 0, 0, 90));
        ctx.begin_path();
        ctx.circle(bx + 2.0, by - 3.0, r * 1.05);
        ctx.fill();

        // Marble body.
        ctx.set_fill_color(Color::from_rgb8(220, 70, 70));
        ctx.begin_path();
        ctx.circle(bx, by, r);
        ctx.fill();
        // Specular highlight.
        ctx.set_fill_color(Color::from_rgba8(255, 255, 255, 180));
        ctx.begin_path();
        ctx.circle(bx - r * 0.35, by + r * 0.35, r * 0.30);
        ctx.fill();
    }

    fn paint_hud(&self, ctx: &mut dyn DrawCtx) {
        let model = self.model.borrow();
        let h = self.bounds.height;
        let w = self.bounds.width;

        let connected = model.transport.borrow().is_connected();

        // Drop-shadow card behind the QR child — only when the QR itself
        // is showing. Once the phone connects we want both to disappear.
        if !connected {
            let badge_size = 180.0_f64.min(w * 0.25).min(h * 0.35);
            let pad = 16.0;
            ctx.set_fill_color(Color::from_rgba8(255, 255, 255, 240));
            ctx.begin_path();
            ctx.rounded_rect(
                w - badge_size - pad - 6.0,
                h - badge_size - pad - 6.0 - MENU_BAR_HEIGHT,
                badge_size + 12.0,
                badge_size + 12.0,
                8.0,
            );
            ctx.fill();
        }

        // Connection-status pill background. The text label child paints
        // on top of this in the framework's child-paint pass.
        let (label_text, fill) = if connected {
            ("Phone connected", Color::from_rgb8(46, 160, 67))
        } else {
            ("Waiting for phone…", Color::from_rgb8(120, 120, 130))
        };
        ctx.set_fill_color(fill);
        ctx.begin_path();
        ctx.rounded_rect(16.0, h - MENU_BAR_HEIGHT - 30.0, 220.0, 26.0, 12.0);
        ctx.fill();
        // Push the latest text into the cached Label child (cheap when the
        // string is unchanged — Label::set_text early-returns on equality).
        let _ = label_text;
    }

    fn sync_status_label(&mut self, connected: bool) {
        let text = if connected {
            "Phone connected"
        } else {
            "Waiting for phone…"
        };
        if let Some(status) = self.children.get_mut(STATUS_LABEL_IDX) {
            status.set_label_text(text);
        }
    }
}

impl Widget for MarblesWidget {
    fn type_name(&self) -> &'static str {
        "MarblesWidget"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.model
            .borrow_mut()
            .resize_viewport(bounds.width as f32, bounds.height as f32);
        self.position_children();
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn Widget>> {
        &mut self.children
    }

    fn layout(&mut self, available: Size) -> Size {
        self.set_bounds(Rect::new(0.0, 0.0, available.width, available.height));
        available
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        self.step_simulation();
        self.sync_qr_visibility();
        let connected = self.model.borrow().transport.borrow().is_connected();
        self.sync_status_label(connected);
        self.paint_scene_2d(ctx);
        self.paint_hud(ctx);
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

fn lerp_u8(a: u8, b: u8, t: f64) -> u8 {
    let af = a as f64;
    let bf = b as f64;
    (af + (bf - af) * t).round().clamp(0.0, 255.0) as u8
}
