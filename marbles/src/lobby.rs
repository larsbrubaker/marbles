//! The big screen while a party gathers: the code to scan on one side, and on the other the start
//! of the course, where everyone who has joined is already rolling about.

use agg_gui::draw_ctx::DrawCtx;
use gfg_pad::qr::QrCode;
use gfg_scene::srgb;
use gfg_toy::{upright, Overlay, Toy};
use glam::{Quat, Vec2};

use crate::hud::{self, unit, Button, INK, PAPER};
use crate::look;
use crate::mode::Mode;
use crate::run::{Action, Session};
use crate::signs::{self, Frame, Line, Stand};

/// The square the code is on: a share of the screen on the left, or low on an upright one.
fn square(size: Vec2) -> (Vec2, f32) {
    if size.x > size.y {
        let side = (size.y * 0.56).min(size.x * 0.36);
        (
            Vec2::new(size.x * 0.25 - side / 2.0, size.y * 0.47 - side / 2.0),
            side,
        )
    } else {
        let side = (size.x * 0.62).min(size.y * 0.36);
        (Vec2::new((size.x - side) / 2.0, size.y * 0.15), side)
    }
}

pub fn buttons(session: &Session, size: Vec2) -> Vec<Button> {
    if let Some(board) = session.picking {
        return crate::picker::buttons(size, board);
    }
    let u = unit(size);
    let small = Vec2::new(78.0, 34.0) * u;
    let mut out = vec![Button {
        at: Vec2::new(size.x - small.x - 10.0 * u, size.y - small.y - 10.0 * u),
        size: small,
        action: Action::Menu,
    }];
    let other = Vec2::new(120.0, 34.0) * u;
    out.push(Button {
        at: out[0].at - Vec2::X * (other.x + 8.0 * u),
        size: other,
        action: Action::Games,
    });
    let is_wide = size.x > size.y;
    if session.net.online.is_some() {
        let small = Vec2::new(92.0, 34.0) * u;
        // Beside the others, clear of the words over the code, or in the other corner.
        let x = if is_wide {
            out[1].at.x - small.x - 8.0 * u
        } else {
            10.0 * u
        };
        out.push(Button {
            at: Vec2::new(x, out[0].at.y),
            size: small,
            action: Action::Steer,
        });
    }
    if session.party && !session.seats.is_empty() && is_wide {
        let small = Vec2::new(100.0, 34.0) * u;
        out.push(Button {
            at: out[1].at - Vec2::X * (small.x + 8.0 * u),
            size: small,
            action: Action::Timing,
        });
    }
    // Side by side over START, or at the foot of an upright screen.
    let can_party = session.is_many() && session.seats.len() >= crate::night::FEWEST;
    let more = [
        can_party.then_some(Action::Night),
        has_link(session).then_some(Action::Invite),
    ];
    let more: Vec<Action> = more.into_iter().flatten().collect();
    let one = Vec2::new(if more.len() > 1 { 150.0 } else { 200.0 }, 40.0) * u;
    let row = more.len() as f32 * (one.x + 10.0 * u) - 10.0 * u;
    let (middle, y) = match is_wide {
        true => (size.x * 0.73, size.y * 0.10 + 74.0 * u),
        false => (size.x / 2.0, 8.0 * u),
    };
    for (i, action) in more.into_iter().enumerate() {
        out.push(Button {
            at: Vec2::new(middle - row / 2.0 + i as f32 * (one.x + 10.0 * u), y),
            size: one,
            action,
        });
    }
    if !session.seats.is_empty() {
        let big = Vec2::new(200.0, 62.0) * u;
        let at = if is_wide {
            Vec2::new(size.x * 0.73 - big.x / 2.0, size.y * 0.10)
        } else {
            let (at, side) = square(size);
            Vec2::new((size.x - big.x) / 2.0, at.y + side * 1.34)
        };
        out.push(Button {
            at,
            size: big,
            action: Action::Go,
        });
    }
    out
}

/// Whether there is a link here to send to friends who are somewhere else.
fn has_link(session: &Session) -> bool {
    session.net.online.is_some() || session.party && session.meets
}

pub fn toy(session: &Session, set: &look::Set, size: Vec2) -> Toy {
    let start = session.sim.start(0, 1);
    // The start sits clear of the code.
    let aside = if size.x > size.y {
        Vec2::new(-2.9, 0.4)
    } else {
        Vec2::new(0.0, -4.0)
    };
    let focus = start + look::to_world(aside).extend(0.0);
    let mut toy = match session.mode {
        Mode::Race(_) | Mode::Level(_) => {
            look::scene(session, set, focus, size, 1.0 - hud::dim(session))
        }
        _ => {
            let aside = if size.x > size.y {
                Vec2::new(-0.95, 0.0)
            } else {
                Vec2::new(0.0, -0.9)
            };
            look::shared(session, set, size, aside, 1.0 - hud::dim(session))
        }
    };
    let f = Frame { size };
    let mut parts = Vec::new();
    let camera = Overlay::facing(f.wide(), size.x / size.y.max(1.0), 0.0);
    if let Some(board) = session.picking {
        crate::picker::over(
            &set.signs,
            &mut parts,
            size,
            board,
            session.mode,
            session.stage_age,
            true,
        );
        toy.overlay = Some(Overlay { camera, parts });
        return toy;
    }
    let (at, side) = square(size);
    let card = Button {
        at: at - Vec2::splat(side * 0.09),
        size: Vec2::splat(side * 1.18),
        action: Action::Together,
    };
    let turn = Quat::IDENTITY;
    set.signs
        .tile(&mut parts, &card, &f, signs::GOLD, turn, 1.0);
    let line = |text: &str, middle: Vec2, high: f32, wide: f32, face: u32, back: u32| Line {
        at: f.toward(f.at(middle), 0.1),
        size: (high * f.unit()).min(wide * f.unit() / set.signs.wide(text)),
        turn: upright(),
        face: srgb(face),
        back: srgb(back),
    };
    let now = session.seconds;
    let still = |i: usize| Stand {
        turn: Quat::from_rotation_y(0.16 * (now * 1.7 + i as f32 * 0.6).sin()),
        ..Stand::STILL
    };
    let name = session.mode.name();
    let over = Vec2::new(
        size.x * if size.x > size.y { 0.73 } else { 0.5 },
        size.y - 74.0 * unit(size),
    );
    let l = line(
        name,
        over,
        30.0 * unit(size),
        size.x * 0.4,
        signs::GOLD,
        signs::PLUM,
    );
    set.signs.write(&mut parts, name, &l, still);
    let title = "SCAN TO PLAY";
    let over = at + Vec2::new(side / 2.0, side * 1.17);
    let l = line(
        title,
        over,
        side * 0.24,
        side * 1.2,
        signs::GOLD,
        signs::PLUM,
    );
    set.signs.write(&mut parts, title, &l, still);
    for b in buttons(session, size) {
        let go = b.action == Action::Go;
        let (text, tint) = match b.action {
            Action::Go => ("START", signs::GOLD),
            Action::Games => ("ALL GAMES", signs::RED),
            Action::Night => ("PARTY NIGHT", signs::RED),
            Action::Invite if session.party => ("FRIENDS AFAR", signs::TEAL),
            Action::Invite => ("SEND THE LINK", signs::TEAL),
            Action::Steer => {
                let steer = session.hands.steer;
                (steer.name(), signs::steer_tint(steer))
            }
            Action::Timing if session.timing.is_some() => ("STOP", signs::TEAL),
            Action::Timing => ("TEST THE TV", signs::TEAL),
            _ => ("MENU", signs::TEAL),
        };
        let beat = 1.0 + f32::from(go) * 0.03 * (now * 4.0).sin();
        set.signs.tile(&mut parts, &b, &f, tint, turn, beat);
        let high = b.size.y * if go { 0.52 } else { 0.37 };
        let middle = b.at + b.size / 2.0 - Vec2::Y * high * 0.36;
        let back = if go { signs::PLUM } else { signs::CREAM };
        let l = line(text, middle, high, b.size.x * 0.84, tint, back);
        set.signs.write(&mut parts, text, &l, |_| Stand::STILL);
    }
    if let Some(t) = &session.timing {
        let at = Vec2::new(size.x * 0.73, size.y * 0.46);
        crate::timing::over(t, &set.signs, &mut parts, &f, at, size.x * 0.44);
    }
    toy.overlay = Some(Overlay { camera, parts });
    toy
}

/// The way into the room.
pub struct Door<'a> {
    pub code: &'a QrCode,
    pub page: &'a str,
    /// Whether anyone can come in yet.
    pub open: bool,
}

/// The code itself, and the small print.
pub fn print(ctx: &mut dyn DrawCtx, session: &Session, door: &Door, size: Vec2) {
    if let Some(board) = session.picking {
        return crate::picker::print(ctx, size, board, Some(&session.record));
    }
    let u = unit(size);
    let (at, side) = square(size);
    let middle = at + Vec2::splat(side / 2.0);
    let (from, long) = (at.as_dvec2(), f64::from(side));
    ctx.set_fill_color(if door.open { PAPER } else { INK });
    ctx.begin_path();
    ctx.rect(from.x, from.y, long, long);
    ctx.fill();
    if door.open {
        // Four squares of light all round, as cameras expect. Whole pixels, so none shows a seam.
        let n = door.code.size;
        let one = (side / (n + 8) as f32).floor().max(1.0);
        let left = (middle.x - one * n as f32 / 2.0).round();
        let top = (middle.y + one * n as f32 / 2.0).round();
        ctx.set_fill_color(INK);
        ctx.begin_path();
        for y in 0..n {
            for x in (0..n).filter(|x| door.code.is_dark(*x, y)) {
                ctx.rect(
                    f64::from(left + x as f32 * one),
                    f64::from(top - (y + 1) as f32 * one),
                    f64::from(one),
                    f64::from(one),
                );
            }
        }
        ctx.fill();
    } else {
        let s = side / 13.0;
        hud::text(ctx, "Opening a room...", middle.x, middle.y, s, PAPER);
        hud::text(
            ctx,
            "This needs the internet",
            middle.x,
            middle.y - s * 1.6,
            s * 0.75,
            PAPER,
        );
    }
    let below = at.y - side * 0.09 - 22.0 * u;
    let address = door.page.trim_start_matches("https://");
    let fit = (size.x * 0.45 / (address.len() as f32 * 0.6)).min(12.0 * u);
    hud::banner(ctx, address, middle.x, below, fit, PAPER);
    if let Some(t) = &session.timing {
        let (_, why) = t.says();
        let big = hud::fit(ctx, &why, 14.0 * u, size.x * 0.44);
        hud::banner(ctx, &why, size.x * 0.73, size.y * 0.42, big, PAPER);
    }
    let side_x = if size.x > size.y {
        size.x * 0.73
    } else {
        size.x / 2.0
    };
    let (what, y) = match session.seats.len() {
        n if session.net.online.is_some() => (
            match (session.sent, n) {
                _ if session.hands.tilt_refused() => {
                    "Motion is turned off. Press TILT to steer another way".to_string()
                }
                (true, _) => "Link copied. Send it to your friends".to_string(),
                (_, 0 | 1) => "Friends scan this, or send them the link".to_string(),
                (_, n) => format!("{n} players in. Any of you can start"),
            },
            size.y * 0.05,
        ),
        _ if session.sent => (
            "Link copied. Friends anywhere can open it and play along".to_string(),
            size.y * 0.05,
        ),
        0 => (
            "Point your phone's camera at the code".to_string(),
            size.y * 0.13,
        ),
        1 => (
            match session.mode {
                Mode::Race(_) | Mode::Level(_) => "1 player in. START to race the clock",
                Mode::Tether(_) => "1 player in. START to roll two at once",
                Mode::Big(_) => "1 player in. START, and the big one is lighter",
                _ => "1 player in. START to play with three bots",
            }
            .to_string(),
            size.y * 0.05,
        ),
        n => (
            format!("{n} players in. Any phone can start"),
            size.y * 0.05,
        ),
    };
    if size.x > size.y {
        let big = hud::fit(ctx, &what, 16.0 * u, size.x * 0.5);
        hud::banner(ctx, &what, side_x, y, big, PAPER);
    } else {
        // With friends, SEND THE LINK has the foot: this goes above START.
        let y = match session.net.online {
            Some(_) => size.y * 0.80,
            None if session.sent => size.y * 0.80,
            None => below - 24.0 * u,
        };
        let big = hud::fit(ctx, &what, 14.0 * u, size.x * 0.92);
        hud::banner(ctx, &what, side_x, y, big, PAPER);
    }
}
