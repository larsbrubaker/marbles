//! A QR-code widget. Opts into agg-gui's per-widget backbuffer so each
//! module is rasterised once and reused as a cached bitmap on subsequent
//! frames. Cheap on the steady-state hot path even with hundreds of modules.

use std::cell::Cell;
use std::rc::Rc;

use agg_gui::color::Color;
use agg_gui::draw_ctx::DrawCtx;
use agg_gui::geometry::Size;
use agg_gui::{Event, EventResult, Rect, Widget};
use qrcodegen::{QrCode, QrCodeEcc};

pub struct QrWidget {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    text: String,
    /// Last text the cached bitmap was painted for. If the live `text`
    /// diverges, we invalidate the cache so the next paint re-rasterises.
    rasterised_text: String,
    cache: agg_gui::widget::BackbufferCache,
    /// Shared visibility flag. The parent flips this when the phone
    /// connects so the QR is hidden once it's served its purpose.
    visible: Rc<Cell<bool>>,
}

impl QrWidget {
    pub fn new<S: Into<String>>(text: S, visible: Rc<Cell<bool>>) -> Self {
        Self {
            bounds: Rect::new(0.0, 0.0, 160.0, 160.0),
            children: Vec::new(),
            text: text.into(),
            rasterised_text: String::new(),
            cache: agg_gui::widget::BackbufferCache::new(),
            visible,
        }
    }

    pub fn set_text(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        self.text.clear();
        self.text.push_str(text);
        self.cache.invalidate();
    }
}

impl Widget for QrWidget {
    fn type_name(&self) -> &'static str {
        "QrWidget"
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn set_bounds(&mut self, bounds: Rect) {
        if (bounds.width - self.bounds.width).abs() > 0.5
            || (bounds.height - self.bounds.height).abs() > 0.5
        {
            self.cache.invalidate();
        }
        self.bounds = bounds;
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn Widget>> {
        &mut self.children
    }

    fn hit_test(&self, _local_pos: agg_gui::Point) -> bool {
        false
    }

    fn is_visible(&self) -> bool {
        self.visible.get()
    }

    fn layout(&mut self, available: Size) -> Size {
        available
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        if self.text != self.rasterised_text {
            self.rasterised_text.clear();
            self.rasterised_text.push_str(&self.text);
        }

        let w = self.bounds.width;
        let h = self.bounds.height;

        // White background covers the full bounds so LCD-mode caches stay
        // happy (opaque dst for any text future). Currently RGBA mode, but
        // the cost is negligible either way.
        ctx.set_fill_color(Color::from_rgb8(255, 255, 255));
        ctx.begin_path();
        ctx.rect(0.0, 0.0, w, h);
        ctx.fill();

        let qr = match QrCode::encode_text(&self.text, QrCodeEcc::Low) {
            Ok(qr) => qr,
            Err(_) => return,
        };
        let modules = qr.size();
        if modules <= 0 {
            return;
        }

        // 8% quiet zone.
        let pad = w.min(h) * 0.08;
        let inner_w = w - 2.0 * pad;
        let inner_h = h - 2.0 * pad;
        let module_size = inner_w.min(inner_h) / modules as f64;
        let origin_x = pad + (inner_w - module_size * modules as f64) * 0.5;
        let origin_y = pad + (inner_h - module_size * modules as f64) * 0.5;

        ctx.set_fill_color(Color::from_rgb8(0, 0, 0));
        for j in 0..modules {
            for i in 0..modules {
                if !qr.get_module(i, j) {
                    continue;
                }
                let x = origin_x + i as f64 * module_size;
                // qrcodegen is row-major top-down; agg-gui is Y-up.
                let y = origin_y + (modules - 1 - j) as f64 * module_size;
                ctx.begin_path();
                ctx.rect(x, y, module_size + 0.5, module_size + 0.5);
                ctx.fill();
            }
        }
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }

    fn backbuffer_cache_mut(&mut self) -> Option<&mut agg_gui::widget::BackbufferCache> {
        // When the widget is hidden, returning None drops the backbuffer
        // path entirely so `paint_subtree` skips the cached blit as well.
        // Without this guard the framework's invisible-widget branch still
        // composites whatever bitmap the cache holds.
        if !self.visible.get() {
            return None;
        }
        Some(&mut self.cache)
    }
}
