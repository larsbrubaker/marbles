//! QR-code rendering helper.
//!
//! Generates a QR module grid via [`qrcodegen`] and paints each dark module
//! as a filled rect through agg-gui's [`DrawCtx`]. Cheap, one-color, no
//! image decoding required.

use agg_gui::color::Color;
use agg_gui::draw_ctx::DrawCtx;
use agg_gui::geometry::Rect;
use qrcodegen::{QrCode, QrCodeEcc};

/// Draw a QR code encoding `text` into the rectangle `rect` (Y-up, parent-
/// local coordinates). A small white border padding is added inside the
/// rect so scanners don't fail on the bounding contrast edge.
pub fn draw(ctx: &mut dyn DrawCtx, rect: Rect, text: &str) {
    let qr = match QrCode::encode_text(text, QrCodeEcc::Low) {
        Ok(qr) => qr,
        Err(_) => return,
    };

    let modules = qr.size();
    if modules <= 0 {
        return;
    }

    let pad = (rect.width.min(rect.height)) * 0.08;
    let inner_x = rect.x + pad;
    let inner_y = rect.y + pad;
    let inner_w = rect.width - 2.0 * pad;
    let inner_h = rect.height - 2.0 * pad;

    // White background.
    ctx.set_fill_color(Color::from_rgb8(255, 255, 255));
    ctx.begin_path();
    ctx.rect(rect.x, rect.y, rect.width, rect.height);
    ctx.fill();

    let module_size = inner_w.min(inner_h) / modules as f64;
    let origin_x = inner_x + (inner_w - module_size * modules as f64) * 0.5;
    let origin_y = inner_y + (inner_h - module_size * modules as f64) * 0.5;

    ctx.set_fill_color(Color::from_rgb8(0, 0, 0));
    ctx.begin_path();
    for j in 0..modules {
        for i in 0..modules {
            if qr.get_module(i, j) {
                let x = origin_x + i as f64 * module_size;
                // qrcodegen rows are top-down, agg-gui is Y-up; flip the row index.
                let y = origin_y + (modules - 1 - j) as f64 * module_size;
                ctx.rect(x, y, module_size + 0.5, module_size + 0.5);
            }
        }
    }
    ctx.fill();
}
