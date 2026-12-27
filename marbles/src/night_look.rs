//! Party night on the big screen: each round's card, everyone's points between rounds with the
//! three games the last of them picks from, and at the end who won.

use agg_gui::draw_ctx::DrawCtx;
use gfg_scene::srgb;
use gfg_toy::{ease, upright, Overlay, Part as Piece, Toy};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::hud::{self, unit, Button, BARK, GOLD as PAINT_GOLD, PAPER};
use crate::knockout::NAMES;
use crate::look::{self, COLORS};
use crate::mode::Mode;
use crate::night::{Night, Part, ROUNDS};
use crate::run::{Action, Session};
use crate::signs::{arrive, stars, Frame, Line, Stand, CREAM, GOLD, PLUM, RED, TEAL};

/// Where the three to pick from stand: in a row along the foot.
fn tiles(size: Vec2, offer: [Mode; 3]) -> [Button; 3] {
    let gap = size.x * 0.02;
    let wide = ((size.x - 4.0 * gap) / 3.0).min(300.0 * unit(size));
    let high = (wide * 0.42).min(size.y * 0.17);
    let left = (size.x - 3.0 * wide - 2.0 * gap) / 2.0;
    std::array::from_fn(|i| Button {
        at: Vec2::new(left + i as f32 * (wide + gap), size.y * 0.09),
        size: Vec2::new(wide, high),
        action: Action::Mode(offer[i]),
    })
}

/// What there is to press while a night's own picture is up: the way out, and on the screen of
/// whoever picks the next round, the three to pick from. A big screen has only the way out: its
/// players pick on their phones, and begin the next game there. Once a night with friends is over
/// there is a way on.
pub(crate) fn buttons(session: &Session, size: Vec2) -> Vec<Button> {
    let mut out = vec![hud::menu(size)];
    match session.night.as_ref().map(|n| n.part) {
        Some(Part::Pick(who, offer)) if session.net.online == Some(who) => {
            out.extend(tiles(size, offer));
        }
        Some(Part::Over) if session.net.online.is_some() => {
            let big = Vec2::new(200.0, 54.0) * unit(size);
            out.push(Button {
                at: Vec2::new((size.x - big.x) / 2.0, size.y * 0.05),
                size: big,
                action: Action::Mode(session.mode),
            });
        }
        _ => {}
    }
    out
}

pub fn toy(session: &Session, set: &look::Set, night: &Night, size: Vec2) -> Toy {
    let dim = 0.5;
    let mut toy = match session.mode.is_race() {
        true => look::scene(session, set, session.sim.start(0, 1), size, dim),
        false => look::shared(session, set, size, Vec2::ZERO, dim),
    };
    let f = Frame { size };
    let mut parts = Vec::new();
    let signs = &set.signs;
    let write =
        |parts: &mut Vec<Piece>, text: &str, x: f32, y: f32, high: f32, wide, face, age: f32| {
            let line = Line {
                at: f.at(Vec2::new(size.x * x, size.y * y)),
                size: (high * size.y * f.unit()).min(size.x * f.unit() * wide / signs.wide(text)),
                turn: upright(),
                face: srgb(face),
                back: srgb(PLUM),
            };
            signs.write(parts, text, &line, |i| arrive(i, age, 1e9));
        };
    let age = night.age;
    let party = |parts: &mut Vec<Piece>, y: f32, color: usize| {
        let tints = [GOLD, RED, TEAL, CREAM, COLORS[color % 8]];
        let at = f.at(Vec2::new(size.x / 2.0, size.y * y));
        stars(
            signs,
            parts,
            at,
            f.wide() * 0.5,
            age - 0.2,
            upright(),
            &tints,
        );
    };
    match night.part {
        Part::Card => {
            let round = match night.is_last() {
                true => "FINAL ROUND".to_string(),
                false => format!("ROUND {} OF {ROUNDS}", night.round()),
            };
            write(&mut parts, &round, 0.5, 0.74, 0.09, 0.8, CREAM, age);
            let name = session.mode.name();
            write(&mut parts, name, 0.5, 0.47, 0.20, 0.86, GOLD, age - 0.4);
            if night.is_last() {
                write(
                    &mut parts,
                    "DOUBLE POINTS",
                    0.5,
                    0.20,
                    0.08,
                    0.7,
                    RED,
                    age - 1.0,
                );
            }
            party(&mut parts, 0.52, 0);
        }
        Part::Pick(..) | Part::Over => {
            let over = night.part == Part::Over;
            let best = night.best();
            let title = match (over, &best[..]) {
                (true, [one]) => format!("{} WINS THE NIGHT", NAMES[one % 8]),
                (true, _) => "A DRAW!".to_string(),
                _ => format!("AFTER ROUND {}", night.round()),
            };
            let tint = match &best[..] {
                [one] if over => COLORS[one % 8],
                _ => CREAM,
            };
            write(&mut parts, &title, 0.5, 0.84, 0.10, 0.9, tint, age);
            if over {
                party(&mut parts, 0.88, best.first().copied().unwrap_or(0));
            }
            let table = night.table();
            let step = row_step(table.len());
            // An upright screen has all its breadth for them, and no more height than fits that.
            let small = size.x < size.y;
            let [knob_x, name_x, points_x, gained_x] = match small {
                true => [0.12, 0.40, 0.70, 0.88],
                false => [0.30, 0.44, 0.60, 0.70],
            };
            let name_wide = if small { 0.40 } else { 0.2 };
            for (i, (color, points, gained)) in table.iter().enumerate() {
                let y = row(i, table.len());
                let most = if small { 0.085 * size.x / size.y } else { 1.0 };
                let high = (step * 0.62).min(most);
                let late = age - 0.3 - i as f32 * 0.08;
                let at = f.at(Vec2::new(size.x * knob_x, size.y * (y + high * 0.36)));
                let ball = high * size.y * f.unit() * 0.42 * ease::pop(late / 0.4);
                if ball > 0.01 {
                    let place =
                        Mat4::from_scale_rotation_translation(Vec3::splat(ball), upright(), at);
                    let mut knob = Piece::new(signs.knob, place);
                    knob.tint = srgb(COLORS[color % 8]);
                    parts.push(knob);
                }
                let face = COLORS[color % 8];
                write(
                    &mut parts,
                    NAMES[color % 8],
                    name_x,
                    y,
                    high,
                    name_wide,
                    face,
                    late,
                );
                write(
                    &mut parts,
                    &points.to_string(),
                    points_x,
                    y,
                    high,
                    0.1,
                    CREAM,
                    late,
                );
                if *gained > 0 {
                    let more = format!("+{gained}");
                    write(
                        &mut parts,
                        &more,
                        gained_x,
                        y,
                        high * 0.7,
                        0.1,
                        GOLD,
                        late - 0.4,
                    );
                }
            }
            if let Part::Pick(_, offer) = night.part {
                for (i, b) in tiles(size, offer).iter().enumerate() {
                    let t = (age - 1.0 - i as f32 * 0.1) / 0.4;
                    let grow = ease::pop(t);
                    if grow < 0.01 {
                        continue;
                    }
                    let tint = offer[i].tint();
                    signs.tile(&mut parts, b, &f, tint, Quat::IDENTITY, grow);
                    let name = offer[i].name();
                    let big = (b.size.y * 0.34).min(b.size.x * 0.8 / signs.wide(name));
                    let line = Line {
                        at: f.toward(f.at(b.at + b.size * Vec2::new(0.5, 0.52)), 0.1),
                        size: big * f.unit() * grow,
                        turn: upright(),
                        face: srgb(tint),
                        back: srgb(PLUM),
                    };
                    signs.write(&mut parts, name, &line, |_| Stand::STILL);
                }
            }
        }
        Part::Round => {}
    }
    let camera = Overlay::facing(f.wide(), size.x / size.y.max(1.0), 0.0);
    // The way out, as over any game.
    let menu = hud::menu(size);
    signs.tile(&mut parts, &menu, &f, TEAL, Quat::IDENTITY, 1.0);
    let at = menu.at + menu.size / 2.0;
    let high = 0.37 * menu.size.y / size.y;
    let (x, y) = (at.x / size.x, at.y / size.y - high * 0.36);
    write(&mut parts, "MENU", x, y, high, 0.3, CREAM, 9.0);
    if let (Part::Over, Some(b)) = (night.part, buttons(session, size).get(1)) {
        let grow = ease::pop((age - 1.5) / 0.4).max(0.01);
        signs.tile(&mut parts, b, &f, GOLD, Quat::IDENTITY, grow);
        let line = Line {
            at: f.toward(f.at(b.at + b.size * Vec2::new(0.5, 0.33)), 0.1),
            size: b.size.y * 0.46 * f.unit() * grow,
            turn: upright(),
            face: srgb(GOLD),
            back: srgb(PLUM),
        };
        signs.write(&mut parts, "GO ON", &line, |_| Stand::STILL);
    }
    toy.overlay = Some(Overlay { camera, parts });
    toy
}

/// The points stand in rows between the title and the tiles: how far apart, in shares of the
/// height, and where row `i` is.
fn row_step(many: usize) -> f32 {
    (0.42 / many.max(1) as f32).min(0.11)
}

fn row(i: usize, many: usize) -> f32 {
    let step = row_step(many);
    0.56 + step * (many as f32 / 2.0 - 1.0 - i as f32)
}

/// The small print.
pub fn print(ctx: &mut dyn DrawCtx, session: &Session, night: &Night, size: Vec2) {
    let u = unit(size);
    let cx = size.x / 2.0;
    match night.part {
        Part::Card => {
            let rule = session.mode.rule();
            let big = hud::fit(ctx, rule, 26.0 * u, size.x * 0.9);
            hud::banner(ctx, rule, cx, size.y * 0.36, big, PAPER);
        }
        Part::Pick(who, offer) => {
            let what = match session.net.online == Some(who) {
                true => "You are last: pick the next round".to_string(),
                false => format!("{} is last, and picks the next round", NAMES[who % 8]),
            };
            let big = hud::fit(ctx, &what, 19.0 * u, size.x * 0.9);
            hud::banner(ctx, &what, cx, size.y * 0.285, big, PAINT_GOLD);
            for (b, mode) in tiles(size, offer).iter().zip(offer) {
                let fit = hud::fit(ctx, mode.rule(), b.size.y * 0.16, b.size.x * 0.8);
                let (x, y) = (b.at.x + b.size.x / 2.0, b.at.y + b.size.y * 0.22);
                hud::text(ctx, mode.rule(), x, y, fit, BARK);
            }
        }
        Part::Over => {
            let what = match session.net.online {
                Some(_) => "Another night, or any game you like",
                None => "Another night, or any game you like: it is on your phones",
            };
            let big = hud::fit(ctx, what, 17.0 * u, size.x * 0.9);
            hud::banner(ctx, what, cx, size.y * 0.16, big, PAPER);
        }
        Part::Round => {}
    }
}
