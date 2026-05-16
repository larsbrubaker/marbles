//! Live diagnostics view for the phone link.
//!
//! Inside an agg-gui `Window`, paints (top to bottom):
//!   * the latest accel + gyro values as text,
//!   * a 3-line scrolling graph of `accelerationIncludingGravity` (red/green/blue = x/y/z),
//!   * a 3-line scrolling graph of `rotationRate` (deg/s),
//!   * a compass-style circle with an arrow showing the horizontal tilt
//!     direction and magnitude.

use agg_gui::color::Color;
use agg_gui::draw_ctx::DrawCtx;
use agg_gui::geometry::Size;
use agg_gui::{Event, EventResult, Rect, Widget};

use crate::ui::game_model::{GameModel, Sample3, SharedModel};

const RED: Color = Color::from_rgb8(220, 80, 80);
const GREEN: Color = Color::from_rgb8(70, 180, 90);
const BLUE: Color = Color::from_rgb8(80, 130, 220);
const FRAME: Color = Color::from_rgb8(40, 44, 56);
const PANEL: Color = Color::from_rgb8(28, 30, 38);
const TEXT: Color = Color::from_rgb8(220, 220, 230);

/// History window shown on the X axis of the graphs (seconds).
const GRAPH_WINDOW_SECS: f32 = 5.0;

pub struct DiagnosticsWidget {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    model: SharedModel,
}

impl DiagnosticsWidget {
    pub fn new(model: SharedModel) -> Self {
        Self {
            bounds: Rect::default(),
            children: Vec::new(),
            model,
        }
    }

    fn paint_graph(
        &self,
        ctx: &mut dyn DrawCtx,
        rect: Rect,
        title: &str,
        buf: &std::collections::VecDeque<Sample3>,
        scale: f32,
        now: f32,
    ) {
        // Panel + frame.
        ctx.set_fill_color(FRAME);
        ctx.begin_path();
        ctx.rect(rect.x, rect.y, rect.width, rect.height);
        ctx.fill();

        // Title
        ctx.set_fill_color(TEXT);
        ctx.fill_text_gsv(title, rect.x + 6.0, rect.y + rect.height - 12.0, 12.0);

        // Inner plot area (small margins).
        let pad = 8.0;
        let plot = Rect::new(
            rect.x + pad,
            rect.y + pad,
            rect.width - 2.0 * pad,
            rect.height - 2.0 * pad - 16.0,
        );

        // Zero line.
        ctx.set_stroke_color(Color::from_rgba8(200, 200, 220, 80));
        ctx.set_line_width(1.0);
        let mid_y = plot.y + plot.height * 0.5;
        ctx.begin_path();
        ctx.move_to(plot.x, mid_y);
        ctx.line_to(plot.x + plot.width, mid_y);
        ctx.stroke();

        if buf.is_empty() || plot.width <= 0.0 || plot.height <= 0.0 {
            return;
        }

        let half_h = plot.height * 0.5;
        let map_x = |t: f32| -> f64 {
            let dt = (now - t).clamp(0.0, GRAPH_WINDOW_SECS);
            // Newest sample on the right.
            (plot.x + plot.width) - (dt / GRAPH_WINDOW_SECS) as f64 * plot.width
        };
        let map_y = |v: f32| -> f64 {
            let normalized = (v / scale).clamp(-1.0, 1.0);
            mid_y - (normalized as f64) * half_h
        };

        type Channel = (Color, fn(&Sample3) -> f32);
        let channels: [Channel; 3] = [(RED, |s| s.x), (GREEN, |s| s.y), (BLUE, |s| s.z)];
        for (channel_color, getter) in channels {
            ctx.set_stroke_color(channel_color);
            ctx.set_line_width(1.5);
            ctx.begin_path();
            let mut first = true;
            for s in buf.iter() {
                if now - s.t > GRAPH_WINDOW_SECS {
                    continue;
                }
                let x = map_x(s.t);
                let y = map_y(getter(s));
                if first {
                    ctx.move_to(x, y);
                    first = false;
                } else {
                    ctx.line_to(x, y);
                }
            }
            if !first {
                ctx.stroke();
            }
        }
    }

    fn paint_arrow(&self, ctx: &mut dyn DrawCtx, rect: Rect, model: &GameModel) {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let r = rect.width.min(rect.height) * 0.5 - 8.0;
        if r <= 4.0 {
            return;
        }

        // Outer circle.
        ctx.set_stroke_color(TEXT);
        ctx.set_line_width(2.0);
        ctx.begin_path();
        ctx.circle(cx, cy, r);
        ctx.stroke();

        // Cross-hairs.
        ctx.set_stroke_color(Color::from_rgba8(200, 200, 220, 80));
        ctx.set_line_width(1.0);
        ctx.begin_path();
        ctx.move_to(cx - r, cy);
        ctx.line_to(cx + r, cy);
        ctx.move_to(cx, cy - r);
        ctx.line_to(cx, cy + r);
        ctx.stroke();

        // Arrow magnitude == newest accel projected onto the horizontal
        // plane. Same mapping the physics uses: phone +X → world +X, phone
        // +Y → world +Z. We scale by 1/9.81 so a full tilt to one side
        // saturates the circle.
        let (ax, ay, _az) = latest3(&model.accel_history);
        let scale = 1.0 / 9.81;
        let dx = (-ax * scale).clamp(-1.0, 1.0) as f64 * r;
        // Y-up: a forward tilt (negative ay) → arrow points UP (positive screen y).
        let dy = (-ay * scale).clamp(-1.0, 1.0) as f64 * r;

        let tip_x = cx + dx;
        let tip_y = cy + dy;

        ctx.set_stroke_color(RED);
        ctx.set_line_width(3.0);
        ctx.begin_path();
        ctx.move_to(cx, cy);
        ctx.line_to(tip_x, tip_y);
        ctx.stroke();

        // Arrow head — small filled triangle.
        let len = ((dx * dx + dy * dy).sqrt()).max(1e-3);
        let ux = dx / len;
        let uy = dy / len;
        let head_len = 10.0_f64.min(len);
        let head_w = 6.0;
        let bx = tip_x - ux * head_len;
        let by = tip_y - uy * head_len;
        let nx = -uy;
        let ny = ux;
        ctx.set_fill_color(RED);
        ctx.begin_path();
        ctx.move_to(tip_x, tip_y);
        ctx.line_to(bx + nx * head_w, by + ny * head_w);
        ctx.line_to(bx - nx * head_w, by - ny * head_w);
        ctx.close_path();
        ctx.fill();
    }
}

fn latest3(buf: &std::collections::VecDeque<Sample3>) -> (f32, f32, f32) {
    match buf.back() {
        Some(s) => (s.x, s.y, s.z),
        None => (0.0, 0.0, 0.0),
    }
}

impl Widget for DiagnosticsWidget {
    fn type_name(&self) -> &'static str {
        "DiagnosticsWidget"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn Widget>> {
        &mut self.children
    }

    fn layout(&mut self, available: Size) -> Size {
        available
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let model = self.model.borrow();
        let w = self.bounds.width;
        let h = self.bounds.height;

        // Background.
        ctx.set_fill_color(PANEL);
        ctx.begin_path();
        ctx.rect(0.0, 0.0, w, h);
        ctx.fill();

        // Top text rows (gyro + accel latest values).
        let (ax, ay, az) = latest3(&model.accel_history);
        let (gx, gy, gz) = latest3(&model.gyro_history);
        ctx.set_fill_color(TEXT);
        ctx.fill_text_gsv("Gyro (deg/s):", 12.0, h - 14.0, 13.0);
        ctx.fill_text_gsv(
            &format!("X: {gx:>8.4}   Y: {gy:>8.4}   Z: {gz:>8.4}"),
            16.0,
            h - 30.0,
            12.0,
        );

        let graph_w = w - 24.0;
        let graph_h = 90.0;
        let gyro_rect = Rect::new(12.0, h - 30.0 - graph_h - 4.0, graph_w, graph_h);
        let now = model.elapsed_secs();
        self.paint_graph(
            ctx,
            gyro_rect,
            "rotationRate (deg/s)",
            &model.gyro_history,
            360.0,
            now,
        );

        ctx.set_fill_color(TEXT);
        ctx.fill_text_gsv("Accel (m/s²):", 12.0, gyro_rect.y - 18.0, 13.0);
        ctx.fill_text_gsv(
            &format!("X: {ax:>8.4}   Y: {ay:>8.4}   Z: {az:>8.4}"),
            16.0,
            gyro_rect.y - 34.0,
            12.0,
        );

        let accel_rect = Rect::new(12.0, gyro_rect.y - 34.0 - graph_h - 4.0, graph_w, graph_h);
        self.paint_graph(
            ctx,
            accel_rect,
            "accelerationIncludingGravity (m/s²)",
            &model.accel_history,
            12.0,
            now,
        );

        // Arrow circle below.
        let arrow_h = (accel_rect.y - 24.0).max(60.0);
        let arrow_size = arrow_h.min(w - 24.0);
        let arrow_rect = Rect::new(
            (w - arrow_size) * 0.5,
            12.0,
            arrow_size,
            arrow_h.min(arrow_size),
        );
        self.paint_arrow(ctx, arrow_rect, &model);
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}
