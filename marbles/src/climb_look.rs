//! What moves on a hill of The Big One, drawn: the big ball, the drawbridges, the posts that hold
//! it, the wooden balls that come down at it, and the buttons and the cradle it is all for. The
//! road itself is `course_look`'s. The picture keeps the ball and everyone in it.

use gfg_scene::srgb;
use gfg_toy::mesh::{frame, At};
use gfg_toy::{Material, Mesh, MeshId, Part, Toy, ToyRenderer};
use glam::{Mat4, Vec2, Vec3};

use crate::climb::BEHIND;
use crate::course_look::turned_peg;
use crate::hill::{Hill, BIG_R, BOARD_HALF, BOARD_THICK, GAP, LOG_R};
use crate::look::{self, brass, paint, wood, RED, TEAL, YELLOW};
use crate::run::{Seat, Session};
use crate::signs::{CREAM, GOLD, PLUM};
use crate::together;

/// How much further back than a race's the camera stands: the ball is three marbles wide.
const BACK: f32 = 1.2;

pub(crate) struct HillSet {
    hill: &'static Hill,
    big: MeshId,
    board: MeshId,
    post: MeshId,
    log: MeshId,
    button: MeshId,
    cradle: MeshId,
}

/// Teal enamel with a gold belt, and a star's worth of studs at each end of its axle: it shows
/// how it rolls from any side.
fn big_ball() -> Mesh {
    let mut m = Mesh::new();
    m.ball(Vec3::ZERO, BIG_R, paint(TEAL));
    let mut cap = |way: Vec3, r: f32, c: u32| {
        // A small ball sunk in the big one shows a round cap.
        let deep = (BIG_R * BIG_R - r * r).sqrt();
        let small = r * 1.3;
        let at = way.normalize() * (deep - (small * small - r * r).sqrt() + 0.014);
        m.ball(at, small, (Material::Lacquer, srgb(c)));
    };
    for i in 0..8 {
        let s = |bit: usize| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
        cap(Vec3::new(s(0), s(1), s(2)), 0.3, CREAM);
    }
    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
        cap(way, 0.42, GOLD);
        cap(-way, 0.42, GOLD);
    }
    m
}

/// A wooden ball with a red band: what to look out for.
fn log() -> Mesh {
    let mut m = Mesh::new();
    m.ball(Vec3::ZERO, LOG_R, wood());
    let band: Vec<Vec2> = (0..=6)
        .map(|i| {
            let z = 0.34 * (i as f32 / 3.0 - 1.0);
            Vec2::new((1.0 - z * z).sqrt(), z) * LOG_R * 1.02
        })
        .collect();
    m.turned(Vec3::ZERO, &band, paint(RED));
    m
}

/// A drawbridge about its hinge, along x, its top at 0.
fn board() -> Mesh {
    let mut m = Mesh::new();
    const PLANKS: usize = 5;
    let long = GAP / PLANKS as f32;
    for i in 0..PLANKS {
        let at = Vec3::new(long * (i as f32 + 0.5), 0.0, -0.07);
        let size = Vec3::new(long - 0.03, BOARD_HALF * 2.0, 0.14);
        m.rounded_box(At::flat(at), size, 0.03, wood());
    }
    let low = -(0.14 + (BOARD_THICK - 0.14) / 2.0);
    for side in [-1.0f32, 1.0] {
        let at = Vec3::new(GAP / 2.0, side * (BOARD_HALF - 0.35), low);
        let size = Vec3::new(GAP - 0.1, 0.3, BOARD_THICK - 0.14);
        m.rounded_box(At::flat(at), size, 0.03, paint(RED));
    }
    let hinge = Vec3::Y * (BOARD_HALF + 0.08);
    let low = Vec3::Z * -0.12;
    m.tube(&[low - hinge, low + hinge], 0.09, 0.0, brass());
    m
}

/// A plate to roll on: a brass rim round a button that is lit until somebody has.
fn button() -> Mesh {
    let mut m = Mesh::new();
    let rim = [
        (0.52, 0.0),
        (0.66, 0.0),
        (0.66, 0.02),
        (0.6, 0.035),
        (0.52, 0.03),
    ];
    m.turned(Vec3::ZERO, &rim.map(Vec2::from), brass());
    let top = [(0.53, 0.0), (0.53, 0.015), (0.0, 0.03)];
    let white = (Material::Lacquer, Vec3::ONE);
    m.turned(Vec3::ZERO, &top.map(Vec2::from), white);
    m
}

/// Rings on the deck about the ball's place, flat enough to roll over.
fn cradle() -> Mesh {
    let mut m = Mesh::new();
    for (r, c) in [(1.9, GOLD), (1.45, PLUM), (1.0, GOLD), (0.55, CREAM)] {
        let up = 0.008 + (1.9 - r) * 0.008;
        let disc = [(r, 0.0), (r, up), (0.0, up)];
        m.turned(Vec3::ZERO, &disc.map(Vec2::from), paint(c));
    }
    m
}

impl HillSet {
    pub fn new(hill: &'static Hill, renderer: &mut ToyRenderer) -> HillSet {
        let mut post = Mesh::new();
        turned_peg(&mut post, Vec3::ZERO, YELLOW);
        HillSet {
            hill,
            big: renderer.add(big_ball()),
            board: renderer.add(board()),
            post: renderer.add(post),
            log: renderer.add(log()),
            button: renderer.add(button()),
            cradle: renderer.add(cradle()),
        }
    }

    pub fn meshes(&self) -> [MeshId; 6] {
        [
            self.big,
            self.board,
            self.post,
            self.log,
            self.button,
            self.cradle,
        ]
    }

    pub fn parts(&self, session: &Session, out: &mut Vec<Part>) {
        let sim = &session.sim;
        let put = |i: usize| {
            let pose = session.thing(i);
            Mat4::from_rotation_translation(pose.turn, pose.at)
        };
        // In `Sim::climbing`'s order.
        let gates = self.hill.gates.len();
        let stops = self.hill.top();
        out.push(Part::new(self.big, put(0)));
        for i in 0..gates {
            out.push(Part::new(self.board, put(1 + i)));
        }
        for i in 0..stops {
            // Under the floor until they are wanted, and only just: not to be seen from below.
            let place = put(1 + gates + i);
            let rest = self.hill.rests[i + 1].middle.z;
            if place.w_axis.z > rest - 1.0 {
                for side in crate::climb::STOPS {
                    let place = place * Mat4::from_translation(Vec3::Y * side);
                    out.push(Part::new(self.post, place));
                }
            }
        }
        for i in 0.. {
            let n = 1 + gates + stops + i;
            if n >= sim.things().len() {
                break;
            }
            if sim.log_is_out(i) {
                out.push(Part::new(self.log, put(n)));
            }
        }
        let beat = 0.5 + 0.5 * (session.seconds * 5.0).sin();
        for (i, gate) in self.hill.gates.iter().enumerate() {
            let open = sim.is_open(i);
            let turn = frame(gate.way.extend(0.0));
            let at = gate.button + Vec3::Z * if open { -0.012 } else { 0.0 };
            let mut b = Part::new(self.button, Mat4::from_rotation_translation(turn, at));
            b.tint = srgb(if open { TEAL } else { RED });
            b.glow = if open { 0.1 } else { 0.35 + 0.5 * beat };
            out.push(b);
        }
        let top = self.hill.rests[stops].middle;
        let mut cradle = Part::new(self.cradle, Mat4::from_translation(top));
        cradle.glow = if sim.climbed().1 {
            0.7
        } else {
            0.12 + 0.15 * beat
        };
        out.push(cradle);
    }
}

/// Everyone and the ball on one picture, moved `aside` in shares of half of it.
pub fn toy(session: &Session, set: &look::Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    let ball = session.thing(0).at;
    // Whoever has gone, or hangs back, does not take the ball off the picture.
    let with = |s: &&Seat| !s.away && s.focus.distance(ball) < BEHIND;
    let mut at: Vec<Vec3> = session.seats.iter().filter(with).map(|s| s.focus).collect();
    at.push(ball - Vec3::Z * (BIG_R - 0.36));
    // A little of what is coming.
    let next = session.sim.hill().map(|h| {
        let (reached, _) = session.sim.climbed();
        h.rests[(reached + 1).min(h.top())].middle
    });
    if let Some(next) = next {
        at.push(ball + (next - ball).clamp_length_max(3.0));
    }
    let mut toy = together::on_one(session, set, &at, size, aside, dim);
    if session.eye.is_none() {
        let c = &mut toy.camera;
        c.eye = c.target + (c.eye - c.target) * BACK;
        c.far *= BACK;
    }
    toy
}
