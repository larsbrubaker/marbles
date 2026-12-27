//! What floats over a match of Knockout: everyone's points along the top in their colours, the
//! words the whole room is told, and at the end who won.

use gfg_scene::srgb;
use gfg_toy::{ease, upright, Part};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::hud;
use crate::knockout::NAMES;
use crate::look::COLORS as COLORS_OF;
use crate::mode::Mode;
use crate::pitch::end;
use crate::run::{Session, Stage, HZ};
use crate::signs::{self, arrive, words, Frame, Line, Signs, Stand, CREAM, GOLD, PLUM, RED, TEAL};
use crate::teams::COLORS;

pub fn over(session: &Session, signs: &Signs, parts: &mut Vec<Part>, size: Vec2) {
    let f = Frame { size };
    let top = f.at(size).z;
    if session.mode.is_together() {
        return together(session, signs, parts, &f);
    }
    match session.stage {
        Stage::Play => {
            let u = f.unit() * hud::unit(size);
            let small = size.x < size.y;
            // Under the buttons on an upright phone, between them on anything wider.
            let z = top - if small { 74.0 } else { 27.0 } * u;
            let room = f.wide() - if small { 12.0 } else { 200.0 } * u;
            tally(session, signs, parts, room, z, 0.86f32.min(30.0 * u));
            if let Some(word) = &session.bout.shout {
                words(signs, parts, word, &f, 0);
            }
        }
        Stage::Done => {
            let age = session.stage_age;
            let color = match session.mode.contest() {
                Some(_) => session.bout.clock.winner.map(|t| COLORS[t]),
                None if session.mode == Mode::Paint => {
                    let winner = session.bout.clock.winner;
                    winner.map(|i| session.seats[i].color % 8)
                }
                None if session.is_pack() => {
                    let first = session.seats.iter().find(|s| s.place == Some(0));
                    first.map(|s| s.color % 8)
                }
                None => session.bout.champion().map(|i| session.seats[i].color % 8),
            };
            // With nobody's name on it, it was a draw.
            if color.is_none() && !session.bout.clock.done {
                return;
            }
            let text = color.map_or("DRAW".into(), |c| format!("{} WINS", NAMES[c]));
            let tint = color.map_or(CREAM, |c| COLORS_OF[c]);
            let big = 2.1f32.min(f.wide() * 0.86 / signs.wide(&text));
            let z = f.at(Vec2::new(0.0, hud::cards_top(size, Stage::Done))).z;
            let at = Vec3::new(0.0, 0.0, z + 1.65 + big * 0.5);
            let line = Line {
                at,
                size: big,
                turn: upright(),
                face: srgb(tint),
                back: srgb(PLUM),
            };
            signs.write(parts, &text, &line, |i| arrive(i, age, 1e9));
            let tints = [GOLD, RED, TEAL, CREAM, tint];
            let wide = f.wide() * 0.5;
            signs::stars(signs, parts, at, wide, age - 0.2, upright(), &tints);
            tally(session, signs, parts, f.wide() * 0.94, z + 1.25, 1.0);
        }
        _ => {}
    }
}

/// The time everyone shares, and at the end that they made it.
fn together(session: &Session, signs: &Signs, parts: &mut Vec<Part>, f: &Frame) {
    let size = f.size;
    let clock = crate::run::time(session.team_time());
    let mut write = |text: &str, z: f32, big: f32, face: u32, age: f32| {
        let line = Line {
            at: Vec3::new(0.0, 0.0, z),
            size: big,
            turn: upright(),
            face: srgb(face),
            back: srgb(PLUM),
        };
        signs.write(parts, text, &line, |i| arrive(i, age, 1e9));
    };
    match session.stage {
        Stage::Play => {
            let u = f.unit() * hud::unit(size);
            let small = size.x < size.y;
            let z = f.at(size).z - if small { 84.0 } else { 40.0 } * u;
            write(&clock, z, 34.0 * u, CREAM, 9.0);
            if let Some(word) = &session.bout.shout {
                words(signs, parts, word, f, 0);
            }
        }
        Stage::Done => {
            let age = session.stage_age;
            let best = session.is_solo() && session.best_yet;
            let text = if best { "BEST YET!" } else { "MADE IT!" };
            let big = 2.1f32.min(f.wide() * 0.86 / signs.wide(text));
            let z = f.at(Vec2::new(0.0, hud::cards_top(size, Stage::Done))).z;
            write(text, z + 1.65 + big * 0.5, big, GOLD, age);
            write(&clock, z + 1.05, 1.0, CREAM, age - 0.4);
            let at = Vec3::new(0.0, 0.0, z + 1.65 + big * 0.5);
            let tints = [GOLD, RED, TEAL, CREAM];
            signs::stars(
                signs,
                parts,
                at,
                f.wide() * 0.5,
                age - 0.2,
                upright(),
                &tints,
            );
        }
        _ => {}
    }
}

/// The points: everyone's, or two teams' with the clock between them.
fn tally(session: &Session, signs: &Signs, parts: &mut Vec<Part>, room: f32, z: f32, big: f32) {
    if session.mode.contest().is_none() {
        row(session, signs, parts, room, z, big);
        if session.mode != Mode::Paint || session.stage != Stage::Play {
            return;
        }
    }
    let goals = session.sim.goals();
    let left = session.bout.clock.left;
    let clock = format!("{}:{:02}", left / HZ / 60, left / HZ % 60);
    let hurry = left < 10 * HZ && session.stage == Stage::Play;
    let face = srgb(if hurry { RED } else { CREAM });
    if session.mode == Mode::Paint {
        // Under everyone's points.
        let small = big * 0.7;
        let line = Line {
            at: Vec3::new(0.0, 0.0, z - big * 0.95 - small * 0.33),
            size: small,
            turn: upright(),
            face,
            back: srgb(PLUM),
        };
        return signs.write(parts, &clock, &line, |_| Stand::STILL);
    }
    let mut write = |text: &str, x: f32, face: Vec3, size: f32| {
        let at = Vec3::new(x, 0.0, z - size * 0.33);
        let line = Line {
            at,
            size,
            turn: upright(),
            face,
            back: srgb(PLUM),
        };
        signs.write(parts, text, &line, |_| Stand::STILL);
    };
    write(&clock, 0.0, face, big);
    let apart = (big * 2.7).min(room * 0.36);
    for t in 0..2 {
        let color = srgb(COLORS_OF[COLORS[t]]);
        write(&goals[t].to_string(), end(t) * apart, color, big * 1.45);
    }
}

/// A seat's points. A share of the floor gets its tenths at the end if it looks level with the
/// best and is not.
fn points(session: &Session, who: usize) -> String {
    if session.is_pack() {
        return session.standing(who).to_string();
    }
    let scores = &session.bout.scores;
    let own = scores.get(who).copied().unwrap_or(0);
    let best = scores.iter().max().copied().unwrap_or(0);
    let level = scores.iter().filter(|s| **s == best).count() > 1;
    let close = session.bout.clock.winner.is_some() && own == best && level;
    if session.mode == Mode::Paint && session.stage == Stage::Done && close {
        let (each, all) = session.sim.covered();
        return format!("{:.1}", each[who] as f32 * 100.0 / all as f32);
    }
    own.to_string()
}

/// Everyone's colour and points in a row about the middle, no wider than `room`, `z` up and `big` high.
fn row(session: &Session, signs: &Signs, parts: &mut Vec<Part>, room: f32, z: f32, big: f32) {
    let many = session.seats.len() as f32;
    let step = (big * 2.5).min(room / many);
    let big = big.min(step / 2.1);
    for (i, seat) in session.seats.iter().enumerate() {
        let out = session.stage == Stage::Play && session.sim.state(i).out;
        let x = (i as f32 - (many - 1.0) / 2.0) * step;
        let scored = seat
            .word
            .as_ref()
            .filter(|w| w.text == "KNOCKOUT!" || w.text == "WINNER!");
        let hop = scored.map_or(0.0, |w| ease::flash(w.age / 0.5));
        let ball = big * if out { 0.26 } else { 0.42 } * (1.0 + 0.5 * hop);
        let at = Vec3::new(x - big * 0.5, 0.0, z);
        let mut knob = Part::new(
            signs.knob,
            Mat4::from_scale_rotation_translation(Vec3::splat(ball), upright(), at),
        );
        knob.tint = srgb(COLORS_OF[seat.color % 8]) * if out { 0.45 } else { 1.0 };
        knob.glow = hop * 0.6;
        parts.push(knob);
        let text = points(session, i);
        let line = Line {
            at: Vec3::new(
                x + big * (0.24 + 0.18 * text.len() as f32),
                0.0,
                z - big * 0.33,
            ),
            size: big * 0.92,
            turn: upright(),
            face: srgb(CREAM) * if out { 0.5 } else { 1.0 },
            back: srgb(PLUM),
        };
        signs.write(parts, &text, &line, |_| Stand {
            size: 1.0 + 0.5 * hop,
            turn: Quat::IDENTITY,
            ..Stand::STILL
        });
    }
}
