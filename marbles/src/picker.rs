//! Every game and course on one board of tiles: the menu's, the big screen's lobby and each phone
//! use the same one. Pressing a tile is `Action::Mode`; `Action::Games` opens and shuts it.

use agg_gui::draw_ctx::DrawCtx;
use gfg_scene::srgb;
use gfg_toy::{ease, upright, Part};
use glam::{Quat, Vec2, Vec3};

use crate::hud::{self, unit, Button, BARK, PAPER};
use crate::mode::Mode;
use crate::run::Action;
use crate::signs::{self, Frame, Line, Signs, Stand};

/// A tile for each game, and last the way back.
pub fn buttons(size: Vec2) -> Vec<Button> {
    let u = unit(size);
    let many = Mode::ALL.len();
    let across = if size.x > size.y { 3 } else { 2 };
    let down = many.div_ceil(across);
    let gap = Vec2::new(12.0, 10.0) * u;
    let room = Vec2::new(size.x - gap.x * 2.0, size.y - 112.0 * u);
    let cell = room / Vec2::new(across as f32, down as f32) - gap;
    let tall = if across == 3 { 96.0 } else { 116.0 };
    let tile = Vec2::new(cell.x.min(250.0 * u), cell.y.min(tall * u));
    let grid = (tile + gap) * Vec2::new(across as f32, down as f32) - gap;
    let left = (size.x - grid.x) / 2.0;
    let top = 14.0 * u + room.y / 2.0 + grid.y / 2.0;
    let mut out: Vec<Button> = (Mode::ALL.iter().enumerate())
        .map(|(i, mode)| {
            let (x, y) = ((i % across) as f32, (i / across) as f32);
            Button {
                at: Vec2::new(
                    left + x * (tile.x + gap.x),
                    top - tile.y - y * (tile.y + gap.y),
                ),
                size: tile,
                action: Action::Mode(*mode),
            }
        })
        .collect();
    let small = Vec2::new(78.0, 34.0) * u;
    out.push(Button {
        at: Vec2::new(10.0 * u, size.y - small.y - 10.0 * u),
        size: small,
        action: Action::Games,
    });
    out
}

/// The tiles and their names, `age` seconds after they came; the one being played is gold.
/// `titled`: there is room at the top to say what this is.
pub fn over(signs: &Signs, parts: &mut Vec<Part>, size: Vec2, now: Mode, age: f32, titled: bool) {
    let f = Frame { size };
    let u = f.unit() * unit(size);
    let line = |at: Vec3, size: f32, face: u32, back: u32| Line {
        at,
        size,
        turn: upright(),
        face: srgb(face),
        back: srgb(back),
    };
    for (i, b) in buttons(size).iter().enumerate() {
        let middle = b.at + b.size / 2.0;
        let Action::Mode(mode) = b.action else {
            signs.tile(parts, b, &f, signs::TEAL, Quat::IDENTITY, 1.0);
            let at = f.toward(f.at(middle) - Vec3::Z * 4.6 * u, 0.1);
            let l = line(at, 12.5 * u, signs::TEAL, signs::CREAM);
            signs.write(parts, "BACK", &l, |_| Stand::STILL);
            continue;
        };
        let t = (age - i as f32 * 0.035) / 0.4;
        let grow = ease::pop(t);
        if grow < 0.01 {
            continue;
        }
        let tint = if mode == now {
            signs::GOLD
        } else {
            mode.tint()
        };
        let turn = Quat::from_rotation_z((1.0 - ease::spring(t)) * 0.3);
        signs.tile(parts, b, &f, tint, turn, grow);
        let name = mode.name();
        let big = (b.size.y * 0.34).min(b.size.x * 0.80 / signs.wide(name)) * f.unit();
        let at = f.toward(f.at(middle + Vec2::Y * b.size.y * 0.02), 0.1);
        let l = line(at, big * grow, tint, signs::PLUM);
        signs.write(parts, name, &l, |_| Stand::STILL);
    }
    if !titled {
        return;
    }
    let title = "PICK A GAME";
    let high = (26.0 * u).min(f.wide() * 0.5 / signs.wide(title));
    let at = f.at(Vec2::new(size.x / 2.0, size.y - 40.0 * unit(size)));
    let l = line(at, high, signs::GOLD, signs::PLUM);
    signs.write(parts, title, &l, |i| signs::arrive(i, age, 1e9));
}

/// What each is, in a line on its tile.
pub fn print(ctx: &mut dyn DrawCtx, size: Vec2) {
    for b in buttons(size) {
        let Action::Mode(mode) = b.action else {
            continue;
        };
        let how = mode.rule();
        let fit = hud::fit(ctx, how, b.size.y * 0.16, b.size.x * 0.80);
        let (x, y) = (b.at.x + b.size.x / 2.0, b.at.y + b.size.y * 0.22);
        hud::text(ctx, how, x, y, fit, BARK);
    }
    let u = unit(size);
    let many = "Alone or with friends: every one of them";
    hud::banner(ctx, many, size.x / 2.0, 8.0 * u, 11.0 * u, PAPER);
}
