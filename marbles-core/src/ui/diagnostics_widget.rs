//! Live diagnostics view for the phone link.
//!
//! Inside an agg-gui `Window`, paints (top to bottom):
//!   * the latest accel + gyro readings (`Label` widgets — backbuffered +
//!     LCD per agg-gui default),
//!   * a 3-line scrolling graph of `accelerationIncludingGravity`,
//!   * a 3-line scrolling graph of `rotationRate`,
//!   * a compass-style circle with an arrow showing the horizontal tilt
//!     direction and magnitude.
//!
//! Text never goes through `fill_text_gsv` here — every string is a `Label`
//! child whose framework-managed CPU backbuffer is rasterised once per
//! text/font/size change and blitted thereafter.

use std::sync::Arc;
use std::time::Duration;

use agg_gui::color::Color;
use agg_gui::draw_ctx::DrawCtx;
use agg_gui::geometry::Size;
use agg_gui::text::Font;
use agg_gui::widgets::Label;
use agg_gui::{Event, EventResult, Rect, Widget};

use crate::ui::game_model::{GameModel, Sample3, SharedModel};

const RED: Color = Color::from_rgb8(220, 80, 80);
const GREEN: Color = Color::from_rgb8(70, 180, 90);
const BLUE: Color = Color::from_rgb8(80, 130, 220);
const FRAME: Color = Color::from_rgb8(40, 44, 56);
const TEXT_COLOR: Color = Color::from_rgb8(220, 220, 230);
const DIAGNOSTICS_UPDATE: Duration = Duration::from_millis(100);

/// History window shown on the X axis of the graphs (seconds).
const GRAPH_WINDOW_SECS: f32 = 5.0;

const ACCEL_TITLE_IDX: usize = 0;
const ACCEL_VALUE_IDX: usize = 1;
const ACCEL_GRAPH_LABEL_IDX: usize = 2;
const GYRO_TITLE_IDX: usize = 3;
const GYRO_VALUE_IDX: usize = 4;
const GYRO_GRAPH_LABEL_IDX: usize = 5;

const ROW_H: f64 = 18.0;
const GRAPH_H: f64 = 90.0;

pub struct DiagnosticsWidget {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    model: SharedModel,
    accel_rect: Rect,
    gyro_rect: Rect,
    arrow_rect: Rect,
    last_paint: std::cell::Cell<Option<web_time::Instant>>,
}

impl DiagnosticsWidget {
    pub fn new(model: SharedModel, font: Arc<Font>) -> Self {
        let title = |s: &str| -> Box<dyn Widget> {
            Box::new(
                Label::new(s, font.clone())
                    .with_font_size(13.0)
                    .with_color(TEXT_COLOR),
            )
        };
        let value = |s: &str| -> Box<dyn Widget> {
            Box::new(
                Label::new(s, font.clone())
                    .with_font_size(13.0)
                    .with_color(TEXT_COLOR),
            )
        };
        let children: Vec<Box<dyn Widget>> = vec![
            title("Accel (m/s²):"),                              // 0
            value("X:    0.0000   Y:    0.0000   Z:    0.0000"), // 1
            title("accelerationIncludingGravity (m/s²)"),        // 2
            title("Gyro (deg/s):"),                              // 3
            value("X:    0.0000   Y:    0.0000   Z:    0.0000"), // 4
            title("rotationRate (deg/s)"),                       // 5
        ];

        Self {
            bounds: Rect::default(),
            children,
            model,
            accel_rect: Rect::default(),
            gyro_rect: Rect::default(),
            arrow_rect: Rect::default(),
            last_paint: std::cell::Cell::new(None),
        }
    }

    fn layout_children(&mut self) {
        let w = self.bounds.width;
        let h = self.bounds.height;
        let pad = 10.0;

        // Layout flows from the TOP of the window downward in screen
        // terms — Y-up means we start at `h - pad` for the first label.
        let mut y = h - pad - ROW_H;

        position(&mut self.children[ACCEL_TITLE_IDX], pad, y, w - 2.0 * pad);
        y -= ROW_H;
        position(
            &mut self.children[ACCEL_VALUE_IDX],
            pad + 6.0,
            y,
            w - 2.0 * pad - 6.0,
        );
        y -= 6.0;

        // Accel graph: title label sits inside the panel at its bottom-
        // left; the graph proper is drawn behind it in `paint`.
        let accel_rect = Rect::new(pad, y - GRAPH_H, w - 2.0 * pad, GRAPH_H);
        self.accel_rect = accel_rect;
        position(
            &mut self.children[ACCEL_GRAPH_LABEL_IDX],
            accel_rect.x + 6.0,
            accel_rect.y + 4.0,
            accel_rect.width - 12.0,
        );
        y = accel_rect.y - 10.0;

        position(
            &mut self.children[GYRO_TITLE_IDX],
            pad,
            y - ROW_H,
            w - 2.0 * pad,
        );
        y -= ROW_H;
        position(
            &mut self.children[GYRO_VALUE_IDX],
            pad + 6.0,
            y - ROW_H,
            w - 2.0 * pad - 6.0,
        );
        y -= ROW_H + 6.0;

        let gyro_rect = Rect::new(pad, y - GRAPH_H, w - 2.0 * pad, GRAPH_H);
        self.gyro_rect = gyro_rect;
        position(
            &mut self.children[GYRO_GRAPH_LABEL_IDX],
            gyro_rect.x + 6.0,
            gyro_rect.y + 4.0,
            gyro_rect.width - 12.0,
        );

        // Arrow circle fills whatever's left at the bottom of the window.
        let arrow_top = gyro_rect.y - 10.0;
        let arrow_h = arrow_top.max(0.0).min(w - 2.0 * pad);
        let arrow_size = arrow_h.min(arrow_top - pad).max(40.0);
        self.arrow_rect = Rect::new(
            (w - arrow_size) * 0.5,
            (arrow_top - arrow_size).max(pad),
            arrow_size,
            arrow_size,
        );
    }

    fn update_value_labels(&mut self, accel: (f32, f32, f32), gyro: (f32, f32, f32)) {
        let (ax, ay, az) = accel;
        let (gx, gy, gz) = gyro;
        self.children[ACCEL_VALUE_IDX]
            .set_label_text(&format!("X: {ax:>8.4}   Y: {ay:>8.4}   Z: {az:>8.4}"));
        self.children[GYRO_VALUE_IDX]
            .set_label_text(&format!("X: {gx:>8.4}   Y: {gy:>8.4}   Z: {gz:>8.4}"));
    }

    fn paint_graph(
        &self,
        ctx: &mut dyn DrawCtx,
        rect: Rect,
        buf: &std::collections::VecDeque<Sample3>,
        scale: f32,
        now: f32,
    ) {
        ctx.set_fill_color(FRAME);
        ctx.begin_path();
        ctx.rect(rect.x, rect.y, rect.width, rect.height);
        ctx.fill();

        let pad = 8.0;
        let plot = Rect::new(
            rect.x + pad,
            rect.y + pad + 14.0,
            rect.width - 2.0 * pad,
            rect.height - 2.0 * pad - 14.0,
        );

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

        ctx.set_stroke_color(TEXT_COLOR);
        ctx.set_line_width(2.0);
        ctx.begin_path();
        ctx.circle(cx, cy, r);
        ctx.stroke();

        ctx.set_stroke_color(Color::from_rgba8(200, 200, 220, 80));
        ctx.set_line_width(1.0);
        ctx.begin_path();
        ctx.move_to(cx - r, cy);
        ctx.line_to(cx + r, cy);
        ctx.move_to(cx, cy - r);
        ctx.line_to(cx, cy + r);
        ctx.stroke();

        let (ax, ay, _az) = latest3(&model.accel_history);
        let scale = 1.0 / 9.81;
        let dx = (-ax * scale).clamp(-1.0, 1.0) as f64 * r;
        let dy = (-ay * scale).clamp(-1.0, 1.0) as f64 * r;
        let tip_x = cx + dx;
        let tip_y = cy + dy;

        ctx.set_stroke_color(RED);
        ctx.set_line_width(3.0);
        ctx.begin_path();
        ctx.move_to(cx, cy);
        ctx.line_to(tip_x, tip_y);
        ctx.stroke();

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

fn position(child: &mut Box<dyn Widget>, x: f64, y: f64, w: f64) {
    let _ = child.layout(Size::new(w, ROW_H));
    child.set_bounds(Rect::new(x, y, w, ROW_H));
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
        self.layout_children();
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
        let (accel, gyro) = {
            let model = self.model.borrow();
            let now = model.elapsed_secs();
            self.paint_graph(ctx, self.accel_rect, &model.accel_history, 12.0, now);
            self.paint_graph(ctx, self.gyro_rect, &model.gyro_history, 360.0, now);
            self.paint_arrow(ctx, self.arrow_rect, &model);
            (latest3(&model.accel_history), latest3(&model.gyro_history))
        };
        self.update_value_labels(accel, gyro);
        self.last_paint.set(Some(web_time::Instant::now()));
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }

    fn needs_draw(&self) -> bool {
        match self.last_paint.get() {
            Some(t) => t.elapsed() >= DIAGNOSTICS_UPDATE,
            None => true,
        }
    }

    fn next_draw_deadline(&self) -> Option<web_time::Instant> {
        self.last_paint.get().map(|t| t + DIAGNOSTICS_UPDATE)
    }
}
