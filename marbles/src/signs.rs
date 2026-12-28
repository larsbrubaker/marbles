//! Lettering and buttons as solid things: moulded letters that drop in, bounce, glint and burst
//! into stars, cut from Titan One and drawn by gfg-toy over the picture (`over`) or lying in a
//! scene (`pad` uses them so). Everything moves by the session's own clock, so a frame can be
//! asked for again and comes out the same.
//!
//! The overlay's units: 10 high, as wide as the picture's shape makes it, the middle at 0;
//! x right, z up. Seen square on, so a point of the screen is a point here (`Frame`).

use std::collections::HashMap;

use agg_gui::text::Font;
use gfg_scene::srgb;
use gfg_toy::ease;
use gfg_toy::letters::Cut;
use gfg_toy::mesh::At;
use gfg_toy::{letters, upright, Material, Mesh, MeshId, Overlay, Part, ToyRenderer};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};

use crate::hands::{Hands, Steer};
use crate::hud;
use crate::knockout::NAMES;
use crate::look::color;
use crate::run::{time, Action, Seat, Session, Stage, Word};

const HIGH: f32 = 10.0;
const CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.:!+";

pub const GOLD: u32 = 0xFFC21A;
pub const RED: u32 = 0xE5352C;
pub const TEAL: u32 = 0x12A59D;
pub const CREAM: u32 = 0xFFF4DC;
/// Behind every letter: a plum so dark it reads over wood and coral alike.
pub const PLUM: u32 = 0x3A1030;

/// The buttons' tiles as they are cut.
const CARD: Vec2 = Vec2::new(5.0, 2.48);
const BAR: Vec2 = Vec2::new(7.6, 1.86);
const SMALL: Vec2 = Vec2::new(2.4, 1.05);
/// One of the picker's.
const GAME: Vec2 = Vec2::new(5.6, 2.15);
const SQUARE: Vec2 = Vec2::new(6.0, 6.0);

struct Glyph {
    face: MeshId,
    back: MeshId,
    size: Vec2,
    /// Its middle's height over the baseline.
    middle: f32,
}

/// A button's painted frame and the maple set in it, cut `own` big.
struct Tile {
    own: Vec2,
    frame: MeshId,
    maple: MeshId,
}

pub struct Signs {
    glyphs: HashMap<char, Glyph>,
    pub star: MeshId,
    tiles: [Tile; 5],
    pub ring: MeshId,
    /// The same ring in lacquer, to be any colour.
    pub hoop: MeshId,
    pub cap: MeshId,
    pub knob: MeshId,
}

/// How one letter stands at a moment, about its own middle.
#[derive(Clone, Copy)]
pub struct Stand {
    pub by: Vec3,
    pub turn: Quat,
    pub size: f32,
    pub glow: f32,
}

impl Stand {
    pub const STILL: Stand = Stand {
        by: Vec3::ZERO,
        turn: Quat::IDENTITY,
        size: 1.0,
        glow: 0.0,
    };
}

/// Where a line of letters goes: its middle on the baseline, its height in units, and the turn
/// that takes the letters' own x-y plane into the scene.
#[derive(Clone, Copy)]
pub struct Line {
    pub at: Vec3,
    pub size: f32,
    pub turn: Quat,
    pub face: Vec3,
    pub back: Vec3,
}

impl Signs {
    pub fn new(renderer: &mut ToyRenderer, font: &Font) -> Signs {
        let white = Cut {
            side: Vec3::new(0.52, 0.42, 0.42),
            ..Cut::default()
        };
        let plate = Cut {
            depth: 0.20,
            bevel: 0.05,
            grow: 0.075,
            side: Vec3::splat(0.7),
            ..Cut::default()
        };
        let mut glyphs = HashMap::new();
        for c in CHARS.chars() {
            let text = c.to_string();
            let (Some(face), Some(back)) = (
                letters(font, &text, &white).pop(),
                letters(font, &text, &plate).pop(),
            ) else {
                continue;
            };
            // A colon is two pieces but one glyph, so `pop` had all of it.
            glyphs.insert(
                c,
                Glyph {
                    size: face.size,
                    middle: face.at.y,
                    face: renderer.add(face.mesh),
                    back: renderer.add(back.mesh),
                },
            );
        }
        // A painted frame, and the maple set in it: two, so a tint paints only the frame.
        let frame = |wide: f32, high: f32| {
            let mut m = Mesh::new();
            let size = Vec3::new(wide, high, 0.5);
            m.rounded_box(Vec3::ZERO, size, 0.16, (Material::Lacquer, Vec3::ONE));
            m
        };
        let inset = |wide: f32, high: f32| {
            let mut m = Mesh::new();
            let size = Vec3::new(wide - 0.36, high - 0.36, 0.2);
            m.rounded_box(Vec3::Z * 0.2, size, 0.09, (Material::Wood, srgb(0xEBBD94)));
            m
        };
        let turned = |p: &[(f32, f32)], look| {
            let p: Vec<Vec2> = p.iter().copied().map(Vec2::from).collect();
            let mut m = Mesh::new();
            m.turned(Vec3::ZERO, &p, look);
            m
        };
        let brass = (Material::Metal, srgb(0xDDAE58));
        // A brass collar with a round lip, one unit across its opening's radius.
        let lip: Vec<(f32, f32)> = (0..=10)
            .map(|i| {
                let a = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                (1.11 + 0.11 * a.cos(), 0.12 + 0.11 * a.sin())
            })
            .rev()
            .collect();
        let mut collar = vec![(1.22, -0.1)];
        collar.extend(lip);
        collar.push((1.0, -0.1));
        let mut dome: Vec<(f32, f32)> = vec![(0.94, -0.2)];
        dome.extend((0..=10).map(|i| {
            let a = i as f32 / 10.0 * std::f32::consts::FRAC_PI_2;
            (0.94 * a.cos().max(0.0).powf(0.55), 0.10 + 0.30 * a.sin())
        }));
        let knob: Vec<(f32, f32)> = (0..=14)
            .map(|i| {
                let a = (i as f32 / 14.0 - 0.5) * std::f32::consts::PI;
                (a.cos().max(0.0), a.sin() * 0.6)
            })
            .collect();
        let star: Vec<Vec2> = (0..10)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 10.0 + std::f32::consts::FRAC_PI_2;
                Vec2::from_angle(a) * if i % 2 == 0 { 0.5 } else { 0.24 }
            })
            .collect();
        let mut cut = Mesh::new();
        cut.cut(
            At::flat(Vec3::ZERO),
            &star,
            0.22,
            0.05,
            (Material::Lacquer, Vec3::ONE),
        );
        Signs {
            glyphs,
            star: renderer.add(cut),
            tiles: [CARD, BAR, SMALL, GAME, SQUARE].map(|own| Tile {
                own,
                frame: renderer.add(frame(own.x, own.y)),
                maple: renderer.add(inset(own.x, own.y)),
            }),
            ring: renderer.add(turned(&collar, brass)),
            hoop: renderer.add(turned(&collar, (Material::Lacquer, Vec3::ONE))),
            cap: renderer.add(turned(&dome, (Material::Lacquer, Vec3::ONE))),
            knob: renderer.add(turned(&knob, (Material::Lacquer, Vec3::ONE))),
        }
    }

    fn advance(&self, c: char, figures: bool) -> f32 {
        let gap = 0.055;
        match self.glyphs.get(&c) {
            // A clock's figures keep their places as they change.
            Some(_) if figures && c.is_ascii_digit() => 0.60 + gap,
            Some(g) => g.size.x + gap,
            None => 0.30,
        }
    }

    /// How wide `text` is at size 1.
    pub fn wide(&self, text: &str) -> f32 {
        let figures = text.starts_with(|c: char| c.is_ascii_digit()) && text.len() > 1;
        text.chars().map(|c| self.advance(c, figures)).sum()
    }

    /// Adds `text` along `line`, each letter standing as `stand` says of its number.
    pub fn write(
        &self,
        parts: &mut Vec<Part>,
        text: &str,
        line: &Line,
        stand: impl Fn(usize) -> Stand,
    ) {
        let figures = text.starts_with(|c: char| c.is_ascii_digit()) && text.len() > 1;
        let mut x = -self.wide(text) / 2.0;
        for (i, c) in text.chars().enumerate() {
            let step = self.advance(c, figures);
            if let Some(g) = self.glyphs.get(&c) {
                let s = stand(i);
                if s.size > 0.01 {
                    let own = Vec3::new(x + step / 2.0, g.middle, 0.0) + s.by;
                    let at = line.at + line.turn * (own * line.size);
                    let turn = line.turn * s.turn;
                    let place = |back: f32| {
                        let at = at - turn * Vec3::Z * back * line.size;
                        let size = Vec3::splat(line.size * s.size);
                        Mat4::from_scale_rotation_translation(size, turn, at)
                    };
                    let mut face = Part::new(g.face, place(0.0));
                    face.tint = line.face;
                    face.glow = s.glow;
                    let mut back = Part::new(g.back, place(0.12));
                    back.tint = line.back;
                    parts.extend([face, back]);
                }
            }
            x += step;
        }
    }
}

/// Letters falling in one after another, landing with a bounce and a flash, swaying while they
/// stay, and shrinking away at the end. `age` and `life` in seconds.
pub(crate) fn arrive(i: usize, age: f32, life: f32) -> Stand {
    let own = age - i as f32 * 0.045;
    let t = own / 0.55;
    let leaving = ((age - (life - 0.28) - i as f32 * 0.012) / 0.24).clamp(0.0, 1.0);
    let sway = (age * 3.2 + i as f32 * 0.55).sin();
    let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let swing = (1.0 - ease::spring(t)) * 0.9 * side;
    Stand {
        by: Vec3::new(0.0, (1.0 - ease::bounce(t)) * 2.6 + leaving * 0.8, 0.0),
        turn: Quat::from_euler(EulerRot::XYZ, 0.10 * sway, 0.22 * sway, swing + 0.03 * sway),
        size: ease::pop(t * 1.6) * (1.0 - ease::smooth(leaving)),
        glow: ease::flash((own - 0.18) / 0.35) * f32::from(own > 0.18) * 0.9,
    }
}

/// One fat number slamming in from the front.
fn slam(age: f32, life: f32) -> Stand {
    let t = age / 0.30;
    let leaving = ((age - (life - 0.16)) / 0.16).clamp(0.0, 1.0);
    Stand {
        by: Vec3::ZERO,
        turn: Quat::from_euler(
            EulerRot::XYZ,
            0.0,
            (1.0 - ease::spring(age / 0.6)) * 0.9,
            (1.0 - ease::pop(t)) * -0.6,
        ),
        size: (1.0 + (1.0 - ease::smooth(t)) * 1.9) * (1.0 - ease::smooth(leaving)),
        glow: ease::flash(age / 0.28),
    }
}

/// Where a point of the screen is in the overlay.
pub struct Frame {
    pub size: Vec2,
}

impl Frame {
    pub fn unit(&self) -> f32 {
        HIGH / self.size.y.max(1.0)
    }

    pub fn wide(&self) -> f32 {
        self.size.x * self.unit()
    }

    /// `p` in the screen's own pixels, y up.
    pub fn at(&self, p: Vec2) -> Vec3 {
        let q = (p - self.size / 2.0) * self.unit();
        Vec3::new(q.x, 0.0, q.y)
    }

    /// The point `near` units nearer the eye than `p` that is still seen at `p`: the overlay is
    /// drawn in perspective, so what stands out would otherwise slide toward the screen's edge.
    pub fn toward(&self, p: Vec3, near: f32) -> Vec3 {
        let camera = Overlay::facing(self.wide(), self.size.x / self.size.y.max(1.0), 0.0);
        let far = (camera.eye - camera.target).length();
        let k = (far - near) / far;
        Vec3::new(p.x * k, p.y - near, p.z * k)
    }
}

/// Stars thrown out from `at`, spinning and falling.
pub fn stars(
    signs: &Signs,
    parts: &mut Vec<Part>,
    at: Vec3,
    wide: f32,
    age: f32,
    up: Quat,
    tints: &[u32],
) {
    const MANY: usize = 22;
    if !(0.0..1.5).contains(&age) {
        return;
    }
    for i in 0..MANY {
        let n = i as f32;
        // Scattered, but the same every time.
        let odd = |k: f32| {
            ((n * 12.9898 + k * 78.233).sin() * 43_758.547)
                .fract()
                .abs()
        };
        let angle = n / MANY as f32 * std::f32::consts::TAU + odd(1.0) * 0.5;
        let speed = 3.6 + 4.2 * odd(2.0);
        let way = Vec2::from_angle(angle) * speed * Vec2::new(1.25, 0.9) + Vec2::Y * 2.2;
        let slow = (1.0 - (-age * 2.2).exp()) / 2.2;
        let fall = Vec2::new(0.0, -4.5 * age * age);
        let from = Vec2::new((odd(3.0) - 0.5) * wide, 0.0);
        let p = from + way * slow * 2.0 + fall;
        let size = (0.45 + 0.5 * odd(4.0))
            * ease::pop(age / 0.18)
            * (1.0 - ease::smooth((age - 0.8) / 0.7));
        if size < 0.01 {
            continue;
        }
        let spin = Quat::from_euler(
            EulerRot::XYZ,
            age * (3.0 + 4.0 * odd(5.0)),
            age * 5.0 * (odd(6.0) - 0.5),
            angle + age * 4.0,
        );
        let place = Mat4::from_scale_rotation_translation(
            Vec3::splat(size),
            up * spin,
            at + up * p.extend(-0.6 + odd(7.0)),
        );
        let mut star = Part::new(signs.star, place);
        star.tint = srgb(tints[i % tints.len()]);
        star.glow = 0.15;
        parts.push(star);
    }
}

pub(crate) fn words(signs: &Signs, parts: &mut Vec<Part>, word: &Word, f: &Frame, who: usize) {
    let count = word.text.len() == 1 && word.text.starts_with(|c: char| c.is_ascii_digit());
    let fit = |most: f32| (f.wide() * 0.86 / signs.wide(&word.text).max(0.1)).min(most);
    let line = |size: f32, z: f32, face: u32| Line {
        at: Vec3::new(0.0, 0.0, z - size * 0.36),
        size,
        turn: upright(),
        face: srgb(face),
        back: srgb(PLUM),
    };
    let tints = [GOLD, RED, TEAL, CREAM, crate::look::COLORS[who % 8]];
    if count {
        signs.write(parts, &word.text, &line(fit(6.2), 0.6, GOLD), |_| {
            slam(word.age, word.life)
        });
        return;
    }
    let (size, z, face) = match word.text.as_str() {
        "GO!" => (fit(5.0), 0.6, GOLD),
        "OFF!" => (fit(4.2), 0.8, RED),
        "CHECKPOINT" => (fit(1.9), 2.4, GOLD),
        text => {
            // A round's winner, in their own colour.
            let own = NAMES
                .iter()
                .position(|n| text.strip_suffix(" WINS!") == Some(n));
            let face = own.map_or(GOLD, |i| crate::look::COLORS[i]);
            (fit(3.6).min(2.2), 2.2, face)
        }
    };
    if word.text != "OFF!" {
        let from = Vec3::new(0.0, 0.4, z);
        let wide = signs.wide(&word.text) * size * 0.8;
        stars(signs, parts, from, wide, word.age - 0.22, upright(), &tints);
    }
    signs.write(parts, &word.text, &line(size, z, face), |i| {
        arrive(i, word.age, word.life)
    });
}

/// The colour each way of steering goes by.
pub fn steer_tint(steer: Steer) -> u32 {
    match steer {
        Steer::Tilt => RED,
        Steer::Stick => TEAL,
        Steer::Swipe => 0x8B45E0,
    }
}

impl Signs {
    /// A tile where a button is, tipped by `turn`, at `size` of its full size: whichever is cut
    /// nearest its shape, so its frame is stretched least.
    pub fn tile(
        &self,
        parts: &mut Vec<Part>,
        b: &hud::Button,
        f: &Frame,
        tint: u32,
        turn: Quat,
        size: f32,
    ) {
        let shape = |s: Vec2| (s.x / s.y).ln();
        let near = |t: &Tile| (shape(t.own) - shape(b.size)).abs();
        let mut tile = &self.tiles[0];
        for t in &self.tiles[1..] {
            if near(t) < near(tile) {
                tile = t;
            }
        }
        let at = f.toward(f.at(b.at + b.size / 2.0), -0.35);
        let s = b.size * f.unit() / tile.own * size;
        let place = Mat4::from_scale_rotation_translation(
            Vec3::new(s.x, s.y, s.min_element()),
            upright() * turn,
            at,
        );
        let mut p = Part::new(tile.frame, place);
        p.tint = srgb(tint);
        parts.extend([p, Part::new(tile.maple, place)]);
    }
}

/// Everything solid that floats over `seat`'s picture. `alone`: this screen is one player's own,
/// so it has their buttons; `size` is its pixels.
pub fn over(session: &Session, signs: &Signs, who: usize, size: Vec2, alone: bool) -> Overlay {
    let f = Frame { size };
    let seat: &Seat = &session.seats[who];
    let mut parts = Vec::new();
    let state = session.sim.state(who);
    let now = session.seconds;
    let line = |at: Vec3, size: f32, face: u32| Line {
        at,
        size,
        turn: upright(),
        face: srgb(face),
        back: srgb(PLUM),
    };
    let still = |i: usize| {
        let sway = (now * 1.7 + i as f32 * 0.6).sin();
        Stand {
            turn: Quat::from_rotation_y(0.16 * sway),
            ..Stand::STILL
        }
    };

    if let Some((what, _)) = session.notice {
        let big = 1.7f32.min(f.wide() * 0.86 / signs.wide(what));
        let at = Vec3::new(0.0, 0.0, f.at(size / 2.0).z + 0.3);
        signs.write(&mut parts, what, &line(at, big, GOLD), still);
    } else if session.is_shared() && session.seats.len() > 1 || !session.mode.is_race() {
        crate::scoreboard::over(session, signs, &mut parts, size);
    } else if session.stage == Stage::Play || !alone {
        let u = f.unit() * hud::unit(size);
        let top = f.at(Vec2::new(size.x / 2.0, size.y)).z;
        let clock = time(state.clock());
        let big = if alone { 34.0 * u } else { 0.95 };
        let at = Vec3::new(0.0, 0.0, top - big * 1.12);
        signs.write(&mut parts, &clock, &line(at, big, CREAM), still);
        if let Some(word) = &seat.word {
            words(signs, &mut parts, word, &f, seat.color);
        } else if let (Some(place), true) = (seat.place, session.seats.len() > 1) {
            let text = ["1ST", "2ND", "3RD", "4TH", "5TH", "6TH", "7TH", "8TH"][place.min(7)];
            let gold = [GOLD, CREAM, 0xE8925A, CREAM][place.min(3)];
            signs.write(
                &mut parts,
                text,
                &line(Vec3::new(0.0, 0.0, 0.2), 3.0, gold),
                still,
            );
        }
    }
    if alone {
        buttons(session, signs, &mut parts, &f, who, &still);
    }
    Overlay {
        camera: Overlay::facing(f.wide(), size.x / size.y.max(1.0), 0.0),
        parts,
    }
}

fn buttons(
    session: &Session,
    signs: &Signs,
    parts: &mut Vec<Part>,
    f: &Frame,
    who: usize,
    still: &dyn Fn(usize) -> Stand,
) {
    let size = f.size;
    if let Some(board) = session.picking {
        let age = session.stage_age;
        return crate::picker::over(signs, parts, size, board, session.mode, age, true);
    }
    let u = f.unit() * hud::unit(size);
    let age = session.stage_age;
    let line = |at: Vec3, size: f32, face: u32, back: u32| Line {
        at,
        size,
        turn: upright(),
        face: srgb(face),
        back: srgb(back),
    };
    for (i, b) in hud::buttons(session, size).iter().enumerate() {
        let middle = f.at(b.at + b.size / 2.0);
        match b.action {
            Action::Pick(steer) => {
                let t = (age - 0.35 - i as f32 * 0.09) / 0.5;
                let grow = ease::pop(t);
                if grow < 0.01 {
                    continue;
                }
                let again = session.stage == Stage::Done && steer == session.hands.steer;
                let sway = (session.seconds * 1.3 + i as f32 * 1.1).sin();
                let turn = Quat::from_euler(
                    EulerRot::XYZ,
                    -0.05,
                    0.10 * sway,
                    (1.0 - ease::spring(t)) * 0.5,
                );
                let tint = if again { GOLD } else { steer_tint(steer) };
                signs.tile(parts, b, f, tint, turn, grow);
                let word = if size.x > size.y { 33.0 } else { 25.0 } * u;
                let at = middle + Vec3::new(0.0, -0.05, 6.0 * u);
                signs.write(
                    parts,
                    steer.name(),
                    &line(at, word * grow, tint, PLUM),
                    |k| still(k + i),
                );
            }
            Action::Menu | Action::Restart => {
                let tint = if b.action == Action::Menu { TEAL } else { RED };
                signs.tile(parts, b, f, tint, Quat::IDENTITY, 1.0);
                let text = if b.action == Action::Menu {
                    "MENU"
                } else {
                    "AGAIN"
                };
                let at = f.toward(middle - Vec3::Z * 4.6 * u, 0.1);
                signs.write(parts, text, &line(at, 12.5 * u, tint, CREAM), |_| {
                    Stand::STILL
                });
            }
            Action::Use(steer) => {
                let tint = steer_tint(steer);
                signs.tile(parts, b, f, tint, Quat::IDENTITY, 1.0);
                let big = b.size.y * f.unit() * 0.42;
                let at = f.toward(middle - Vec3::Z * big * 0.36, 0.1);
                signs.write(parts, steer.name(), &line(at, big, tint, PLUM), |_| {
                    Stand::STILL
                });
            }
            Action::Together | Action::Games | Action::Next | Action::Night | Action::Friends => {
                let grow = ease::pop((age - 0.7) / 0.5);
                if grow < 0.01 {
                    continue;
                }
                let (text, tint) = match b.action {
                    Action::Games => ("ALL GAMES", CREAM),
                    Action::Next => ("NEXT LEVEL", GOLD),
                    Action::Night => ("PARTY NIGHT", RED),
                    Action::Friends => ("WITH FRIENDS", TEAL),
                    _ => ("USE PHONES", GOLD),
                };
                signs.tile(parts, b, f, tint, Quat::IDENTITY, grow);
                let big = (b.size.x * f.unit() * 0.82 / signs.wide(text))
                    .min(b.size.y * f.unit() * 0.5)
                    * grow;
                let at = f.toward(middle - Vec3::Z * big * 0.36, 0.1);
                signs.write(parts, text, &line(at, big, tint, PLUM), still);
            }
            Action::Measure
            | Action::Timing
            | Action::Music
            | Action::Go
            | Action::Mode(_)
            | Action::Levels
            | Action::Page(_)
            | Action::Invite
            | Action::Steer => {}
        }
    }
    if session.notice.is_some() {
        return;
    }
    if session.stage == Stage::Choose {
        let top = f.at(Vec2::new(0.0, hud::cards_top(size, Stage::Choose))).z;
        let name = match session.bound {
            true => "WITH FRIENDS",
            false => session.mode.name(),
        };
        let title = 0.98f32.min(f.wide() * 0.9 / signs.wide(name) / 1.9) * 1.9;
        let at = Vec3::new(0.0, 0.0, top + 44.0 * u);
        signs.write(parts, name, &line(at, title, GOLD, PLUM), |i| {
            arrive(i, age, 1e9)
        });
        stars(
            signs,
            parts,
            at,
            f.wide() * 0.5,
            age - 0.35,
            upright(),
            &[GOLD, RED, TEAL, CREAM],
        );
        return;
    }
    if session.stage == Stage::Done && (!session.mode.is_race() || session.is_pack()) {
        return;
    }
    if session.stage == Stage::Done {
        let top = f.at(Vec2::new(0.0, hud::cards_top(size, Stage::Done))).z;
        let clock = time(session.sim.state(who).clock());
        let big = 1.9f32.min(f.wide() * 0.8 / signs.wide(&clock));
        let at = Vec3::new(0.0, 0.0, top + 36.0 * u);
        signs.write(parts, &clock, &line(at, big, CREAM, PLUM), |i| {
            arrive(i, age - 0.15, 1e9)
        });
        let mark = match (session.seats[who].place, session.seats.len()) {
            (Some(0), 2..) => "YOU WIN!",
            _ if session.best_yet => "BEST YET!",
            _ => "FINISH!",
        };
        let high = at + Vec3::Z * big * 1.02;
        let size = 1.25f32.min(f.wide() * 0.85 / signs.wide(mark));
        signs.write(parts, mark, &line(high, size, GOLD, PLUM), |i| {
            arrive(i, age, 1e9)
        });
        let tints = [GOLD, RED, TEAL, CREAM, crate::look::COLORS[who % 8]];
        stars(
            signs,
            parts,
            high,
            f.wide() * 0.5,
            age - 0.2,
            upright(),
            &tints,
        );
        stars(
            signs,
            parts,
            at,
            f.wide() * 0.8,
            age - 0.7,
            upright(),
            &tints,
        );
        return;
    }

    if session.party || session.net.watching {
        return;
    }
    // The button: a red dome in a brass collar that sinks under the thumb and heats up.
    let (at, r) = Hands::button(size);
    let r = r * f.unit() * 0.82;
    let wound = session.wound(who);
    let down = f32::from(session.seats[who].hand.1);
    let trick = session.gremlin(who).map(|g| g.trick);
    let shake = if wound >= 1.0 && trick.is_none() {
        (session.seconds * 70.0).sin() * 0.03
    } else {
        0.0
    };
    let stand = |deep: f32| {
        let at = f.at(at) + Vec3::new(shake, -deep * r, 0.0);
        Mat4::from_scale_rotation_translation(Vec3::splat(r), upright(), at)
    };
    parts.push(Part::new(signs.ring, stand(0.0)));
    let mut cap = Part::new(signs.cap, stand(0.10 - 0.22 * down));
    cap.tint = srgb(RED).lerp(srgb(GOLD), wound);
    cap.glow = wound * 0.7;
    parts.push(cap);
    let label = match trick {
        Some(trick) => trick.name(),
        None if wound >= 1.0 => "GO!",
        None => "BRAKE",
    };
    let on = f.toward(f.at(at), (0.55 - 0.22 * down) * r) + Vec3::new(shake, 0.0, -r * 0.16);
    let fit = r * 1.25 / signs.wide(label);
    signs.write(
        parts,
        label,
        &line(on, fit.min(r * 0.62), CREAM, PLUM),
        |_| Stand::STILL,
    );

    if let Some(s) = session.hands.stick() {
        let point = |p: (f64, f64)| f.at(Vec2::new(p.0 as f32, p.1 as f32));
        let wide = s.radius as f32 * f.unit();
        let ring =
            Mat4::from_scale_rotation_translation(Vec3::splat(wide), upright(), point(s.centre));
        parts.push(Part::new(signs.ring, ring));
        let knob = Mat4::from_scale_rotation_translation(
            Vec3::splat(wide * 0.46),
            upright(),
            point(s.knob) - Vec3::Y * wide * 0.3,
        );
        let mut knob = Part::new(signs.knob, knob);
        knob.tint = color(session.seats[who].color);
        parts.push(knob);
    }
}
