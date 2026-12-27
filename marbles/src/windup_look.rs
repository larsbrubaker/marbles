//! The wind-up toys drawn: enamelled tin with brass rivets, and a key that turns in each. The
//! shapes are what `windup` rolls marbles against.

use gfg_scene::srgb;
use gfg_toy::mesh::At;
use gfg_toy::{Material, Mesh};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::course::Toy;
use crate::look::{brass, paint, wood, FLOOR, RED, TEAL, YELLOW};
use crate::sim::Pose;
use crate::windup::{face, hip, BEAK, BOX, DRUM, GLOVE_R, PLATE};

type Paint = (Material, Vec3);

const CREAM: u32 = 0xFFF3DC;
const BLACK: u32 = 0x20242C;

fn steel() -> Paint {
    (Material::Metal, srgb(0xB4BEC8))
}

/// Adds `part`, stretched by `size` and stood at `at`.
fn add(m: &mut Mesh, part: &Mesh, at: At, size: Vec3) {
    let first = m.vertices.len() as u32;
    m.vertices.extend(part.vertices.iter().map(|v| {
        let mut v = *v;
        v.pos = (at.at + at.turn * (Vec3::from(v.pos) * size)).to_array();
        v.normal = (at.turn * (Vec3::from(v.normal) / size).normalize_or(Vec3::Z)).to_array();
        v
    }));
    m.indices.extend(part.indices.iter().map(|i| i + first));
}

/// An egg `size` from its middle to each side.
fn egg(m: &mut Mesh, at: impl Into<At>, size: Vec3, look: Paint) {
    let mut ball = Mesh::new();
    // Made small, so it is no finer than it need be.
    sphere(&mut ball, Vec3::ZERO, 0.25, 12, look);
    add(m, &ball, at.into(), size * 4.0);
}

/// A ball too small to see the corners of.
fn bead(m: &mut Mesh, at: Vec3, r: f32, look: Paint) {
    sphere(m, at, r, 7, look);
}

fn sphere(m: &mut Mesh, at: Vec3, r: f32, steps: u32, look: Paint) {
    let half: Vec<Vec2> = (0..=steps)
        .map(|i| {
            let a = (i as f32 / steps as f32 - 0.5) * PI;
            Vec2::new(a.cos().max(0.0), a.sin()) * r
        })
        .collect();
    m.turned(at, &half, look);
}

fn eye(m: &mut Mesh, at: Vec3, way: Vec3, r: f32) {
    bead(m, at, r, paint(CREAM));
    bead(m, at + way * r * 0.5, r * 0.62, paint(BLACK));
}

fn nod(angle: f32) -> Quat {
    Quat::from_rotation_y(angle)
}

/// The key every one is wound with: its shaft goes along x, and it turns about that.
pub(crate) fn key_mesh() -> Mesh {
    let mut m = Mesh::new();
    m.tube(&[Vec3::ZERO, Vec3::X * 0.24], 0.05, 0.0, brass());
    for side in [-1.0f32, 1.0] {
        let at = Vec3::new(0.32, 0.0, side * 0.13);
        m.band(at, 0.105, (0.0, TAU), Vec2::new(0.07, 0.07), brass());
    }
    bead(&mut m, Vec3::X * 0.24, 0.075, brass());
    m
}

/// Crossed brass arms a metre long, along x, to be drawn in and out like a concertina.
pub(crate) fn arms_mesh() -> Mesh {
    const CROSSES: usize = 3;
    let mut m = Mesh::new();
    let step = 1.0 / CROSSES as f32;
    for i in 0..CROSSES {
        let x = i as f32 * step;
        for side in [-1.0f32, 1.0] {
            let y = side * 0.05;
            let ends = [
                Vec3::new(x, y, side * 0.2),
                Vec3::new(x + step, y, -side * 0.2),
            ];
            m.tube(&ends, 0.045, 0.0, brass());
            bead(&mut m, ends[0], 0.06, brass());
            bead(&mut m, ends[1], 0.06, brass());
        }
    }
    m
}

/// Where a toy's key goes, for the toy at `pose`.
pub(crate) fn key(toy: &Toy, pose: &Pose, time: f32) -> Option<Mat4> {
    let on = |at: Vec3, way: Quat| (pose.at + pose.turn * at, pose.turn * way);
    let back = Quat::from_rotation_z(PI);
    let (at, turn) = match *toy {
        Toy::Crab { .. } => on(Vec3::new(-0.36, 0.0, 0.52), back * nod(-0.35)),
        Toy::Bird { .. } => on(Vec3::new(-0.2, 0.0, 0.42), nod(-2.0)),
        Toy::Glove { at, way, .. } => {
            let top = at + (way * BOX.x / 2.0).extend(BOX.z);
            (top, pose.turn * nod(-FRAC_PI_2))
        }
        Toy::Roller { .. } => on(Vec3::new(-0.66, 0.0, 0.62), back),
        _ => return None,
    };
    let turn = turn * Quat::from_rotation_x(time * 2.6);
    Some(Mat4::from_rotation_translation(turn, at))
}

/// Where the arms go that hold a glove out, for the glove at `pose`.
pub(crate) fn arms(toy: &Toy, pose: &Pose) -> Option<Mat4> {
    let Toy::Glove { at, way, .. } = *toy else {
        return None;
    };
    let from = face(at, way);
    let long = (from.distance(pose.at) - GLOVE_R * 0.7).max(0.02);
    let size = Vec3::new(long, 1.0, 1.0);
    Some(Mat4::from_scale_rotation_translation(size, pose.turn, from))
}

/// What of a toy stands still, beside the road or on it.
pub(crate) fn stand(m: &mut Mesh, toy: &Toy) {
    match *toy {
        Toy::Bird { at, from, .. } => {
            let way = Quat::from_rotation_arc(Vec3::X, -from.extend(0.0));
            let hip = hip(at, from);
            let plate = hip - Vec3::Z * 0.74;
            let turned = |at: Vec3| At::new(at, way);
            let size = Vec3::new(0.7, 0.8, 0.1);
            m.rounded_box(turned(plate), size, 0.04, brass());
            let tall = plate.z - FLOOR - 0.05;
            let post = plate.with_z(FLOOR + tall / 2.0);
            m.rounded_box(turned(post), Vec3::new(0.5, 0.6, tall), 0.06, wood());
            let band = plate - Vec3::Z * 0.22;
            m.rounded_box(turned(band), Vec3::new(0.6, 0.7, 0.24), 0.05, paint(YELLOW));
            for side in [-1.0f32, 1.0] {
                let leg = way * Vec3::Y * side * 0.17;
                let knee = way * Vec3::NEG_X * 0.16;
                let foot = plate + leg + Vec3::Z * 0.08;
                let bent = [hip + leg, (hip + foot + leg) / 2.0 + knee, foot];
                m.tube(&bent, 0.045, 0.04, brass());
                bead(m, bent[1], 0.065, brass());
                let toes = way * Vec3::X * 0.24;
                m.tube(&[foot, foot + toes], 0.04, 0.0, brass());
            }
            // What it pecks at.
            let ring = [(0.3, -0.02), (0.3, 0.02), (0.22, 0.026), (0.0, 0.026)];
            m.turned(at, &ring.map(Vec2::from), brass());
            let button = [(0.21, 0.0), (0.21, 0.034), (0.18, 0.04), (0.0, 0.042)];
            m.turned(at, &button.map(Vec2::from), paint(RED));
        }
        Toy::Glove { at, way, plate } => {
            let turn = Quat::from_rotation_arc(Vec3::X, way.extend(0.0));
            let middle = at + (way * BOX.x / 2.0).extend(BOX.z / 2.0);
            m.rounded_box(At::new(middle, turn), BOX, 0.09, paint(TEAL));
            let foot = Vec3::new(BOX.x + 0.12, BOX.y + 0.12, 0.12);
            let under = middle.with_z(at.z + 0.05);
            m.rounded_box(At::new(under, turn), foot, 0.04, paint(RED));
            // A star on each side, a big one within a small, and one on its face.
            for (out, high) in [(Vec3::Y, BOX.y), (Vec3::NEG_Y, BOX.y), (Vec3::X, BOX.x)] {
                let flat = Quat::from_rotation_arc(Vec3::Z, out);
                let on = middle + turn * out * (high / 2.0);
                m.cut(
                    At::new(on, turn * flat),
                    &star(0.34),
                    0.03,
                    0.01,
                    paint(CREAM),
                );
                m.cut(At::new(on, turn * flat), &star(0.2), 0.05, 0.01, paint(RED));
            }
            let slab = Vec3::new(PLATE.y * 2.0, PLATE.x * 2.0, 0.04);
            m.rounded_box(At::new(plate, turn), slab, 0.015, paint(RED));
            let rim = slab - Vec3::new(0.16, 0.16, -0.012);
            m.rounded_box(At::new(plate, turn), rim, 0.015, paint(YELLOW));
        }
        _ => {}
    }
}

/// Ten points, counter-clockwise.
fn star(r: f32) -> Vec<Vec2> {
    (0..20)
        .map(|i| {
            let r = if i % 2 == 0 { r } else { r * 0.62 };
            Vec2::from_angle(i as f32 / 20.0 * TAU) * r
        })
        .collect()
}

/// Which wind-up toy it is, if it is one: every crab is the same mesh, and so on.
pub(crate) fn kind(toy: &Toy) -> Option<usize> {
    match toy {
        Toy::Crab { .. } => Some(0),
        Toy::Bird { .. } => Some(1),
        Toy::Glove { .. } => Some(2),
        Toy::Roller { .. } => Some(3),
        _ => None,
    }
}

/// What of a toy moves, about its own middle and facing x. None for one that is not wound up.
pub(crate) fn mesh(toy: &Toy) -> Option<Mesh> {
    let mut m = Mesh::new();
    match toy {
        Toy::Crab { .. } => crab(&mut m),
        Toy::Bird { .. } => bird(&mut m),
        Toy::Glove { .. } => glove(&mut m),
        Toy::Roller { .. } => roller(&mut m),
        _ => return None,
    }
    Some(m)
}

pub(crate) fn crab_mesh() -> Mesh {
    let mut m = Mesh::new();
    crab(&mut m);
    m
}

fn crab(m: &mut Mesh) {
    let shell = paint(RED);
    let half = |over: bool| -> Vec<Vec2> {
        let from = if over { 0.0 } else { -FRAC_PI_2 };
        let at = (0..=10).map(|i| from + i as f32 / 10.0 * FRAC_PI_2);
        at.map(|a| Vec2::new(a.cos().max(0.0), a.sin())).collect()
    };
    for (over, high, look) in [(true, 0.34, shell), (false, 0.2, paint(CREAM))] {
        let mut part = Mesh::new();
        part.turned(Vec3::ZERO, &half(over), look);
        let size = Vec3::new(0.4, 0.58, high);
        add(m, &part, At::flat(Vec3::Z * 0.36), size);
    }
    let mut rim = Mesh::new();
    rim.band(
        At::new(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2)),
        1.0,
        (0.0, TAU),
        Vec2::new(0.07, 0.05),
        brass(),
    );
    add(m, &rim, At::flat(Vec3::Z * 0.36), Vec3::new(0.4, 0.58, 1.0));
    for side in [-1.0f32, 1.0] {
        let y = side * 0.17;
        let stalk = [Vec3::new(0.2, y, 0.6), Vec3::new(0.27, y, 0.76)];
        m.tube(&stalk, 0.05, 0.0, shell);
        eye(m, Vec3::new(0.28, y, 0.84), Vec3::new(0.9, 0.0, 0.3), 0.12);
        // Legs, three a side, splayed.
        for x in [-0.24f32, -0.06, 0.12] {
            let knee = Vec3::new(x * 1.3, side * 0.7, 0.4);
            let toe = Vec3::new(x * 1.6, side * 0.8, 0.03);
            m.tube(
                &[Vec3::new(x, side * 0.46, 0.3), knee, toe],
                0.045,
                0.05,
                shell,
            );
            bead(m, knee, 0.06, paint(YELLOW));
        }
        // An arm forward to a claw of two halves.
        let wrist = Vec3::new(0.52, side * 0.46, 0.3);
        m.tube(
            &[Vec3::new(0.24, side * 0.44, 0.34), wrist],
            0.07,
            0.0,
            shell,
        );
        bead(m, wrist, 0.09, brass());
        for (turn, size) in [(0.36f32, 0.24), (-0.42, 0.2)] {
            let turn = Quat::from_rotation_z(-side * turn);
            let at = wrist + turn * Vec3::X * size;
            egg(m, At::new(at, turn), Vec3::new(size, 0.09, 0.12), shell);
        }
    }
}

fn bird(m: &mut Mesh) {
    let teal = paint(0x1AA3A8);
    // Its hip is the middle, and x runs to where it pecks; the tail is up behind.
    let lean = nod(0.42);
    egg(
        m,
        At::new(Vec3::new(-0.02, 0.0, 0.16), lean),
        Vec3::new(0.62, 0.36, 0.34),
        teal,
    );
    let belly = Vec3::new(0.08, 0.0, 0.05);
    egg(
        m,
        At::new(belly, lean),
        Vec3::new(0.54, 0.33, 0.28),
        paint(CREAM),
    );
    let tail = Vec3::new(-0.68, 0.0, 0.48);
    egg(
        m,
        At::new(tail, nod(0.62)),
        Vec3::new(0.42, 0.16, 0.08),
        teal,
    );
    let head = Vec3::new(0.78, 0.0, -0.12);
    m.tube(&[Vec3::new(0.35, 0.0, 0.06), head], 0.19, 0.0, paint(CREAM));
    bead(m, head, 0.24, paint(CREAM));
    egg(
        m,
        head + Vec3::new(0.02, 0.0, 0.07),
        Vec3::new(0.25, 0.23, 0.2),
        paint(RED),
    );
    for side in [-1.0f32, 1.0] {
        eye(
            m,
            head + Vec3::new(0.08, side * 0.17, 0.04),
            Vec3::Y * side,
            0.085,
        );
        // A wing of three feathers, each over the last.
        for (i, look) in [paint(CREAM), paint(YELLOW), paint(RED)]
            .into_iter()
            .enumerate()
        {
            let i = i as f32;
            let at = Vec3::new(-0.2 + i * 0.09, side * (0.3 + i * 0.022), 0.24 - i * 0.03);
            let size = Vec3::new(0.38 - i * 0.07, 0.06, 0.19 - i * 0.035);
            egg(m, At::new(at, lean), size, look);
        }
    }
    let way = (BEAK - head).normalize();
    let mut beak = Mesh::new();
    let long = head.distance(BEAK) - 0.16;
    let cone = [(0.0, 0.0), (0.115, 0.0), (0.05, long * 0.6), (0.0, long)];
    beak.turned(Vec3::ZERO, &cone.map(Vec2::from), paint(YELLOW));
    let turn = Quat::from_rotation_arc(Vec3::Z, way);
    add(m, &beak, At::new(head + way * 0.16, turn), Vec3::ONE);
}

fn glove(m: &mut Mesh) {
    let red = paint(RED);
    let r = GLOVE_R;
    // The fist, its fingers folded under in front, and the thumb laid over them.
    egg(
        m,
        Vec3::new(-0.02, 0.0, 0.03),
        Vec3::new(r, r, r * 0.92),
        red,
    );
    let fingers = At::new(Vec3::new(0.12, 0.0, -0.05), nod(0.3));
    egg(m, fingers, Vec3::new(r * 0.72, r * 0.98, r * 0.74), red);
    for side in [-1.0f32, 1.0] {
        let thumb = At::new(
            Vec3::new(0.0, side * r * 0.78, 0.08),
            Quat::from_rotation_z(-side * 0.35) * nod(0.25),
        );
        egg(m, thumb, Vec3::new(0.21, 0.09, 0.1), red);
    }
    let seam = paint(0x8E1B18);
    let across = [-0.62f32, -0.2, 0.2, 0.62].map(|y| y * r);
    for w in across.windows(2) {
        // Over the knuckles, a crease between each two.
        let y = (w[0] + w[1]) / 2.0;
        bead(m, Vec3::new(0.2, y, 0.17), 0.115, red);
    }
    m.tube(&[Vec3::X * -0.36, Vec3::X * -0.27], 0.25, 0.0, paint(CREAM));
    m.tube(&[Vec3::X * -0.31, Vec3::X * -0.29], 0.262, 0.0, seam);
}

fn roller(m: &mut Mesh) {
    let yellow = paint(YELLOW);
    let drum = Vec3::new(DRUM.x, 0.0, DRUM.y);
    let across = Quat::from_rotation_x(FRAC_PI_2);
    let (r, half) = (DRUM.y, DRUM.z);
    let roll = [
        (0.0, -half),
        (r - 0.03, -half),
        (r, 0.03 - half),
        (r, half - 0.03),
        (r - 0.03, half),
        (0.0, half),
    ];
    m.turned(At::new(drum, across), &roll.map(Vec2::from), steel());
    for side in [-1.0f32, 1.0] {
        let y = side * (half + 0.04);
        let hub = drum.with_y(y);
        bead(m, hub, 0.09, brass());
        let fork = [
            hub,
            Vec3::new(0.12, y, 0.72),
            Vec3::new(-0.1, side * 0.3, 0.72),
        ];
        m.tube(&fork, 0.05, 0.08, yellow);
        // A big wheel behind.
        let wheel = Vec3::new(-0.42, side * 0.42, 0.32);
        for (r, wide, look) in [
            (0.32, 0.08, paint(BLACK)),
            (0.24, 0.1, paint(CREAM)),
            (0.19, 0.11, paint(RED)),
            (0.07, 0.13, brass()),
        ] {
            let disc = [(0.0, -wide), (r, -wide), (r, wide), (0.0, wide)];
            m.turned(At::new(wheel, across), &disc.map(Vec2::from), look);
        }
    }
    let boxed = |m: &mut Mesh, at: [f32; 3], size: [f32; 3], look: Paint| {
        m.rounded_box(Vec3::from(at), Vec3::from(size), 0.05, look);
    };
    boxed(m, [-0.12, 0.0, 0.58], [0.9, 0.62, 0.4], yellow);
    // The cab: four posts and a red roof.
    for (x, y) in [(-0.5, 0.24), (-0.5, -0.24), (-0.1, 0.24), (-0.1, -0.24)] {
        boxed(m, [x, y, 0.94], [0.08, 0.08, 0.5], yellow);
    }
    boxed(m, [-0.3, 0.0, 0.84], [0.42, 0.44, 0.16], paint(BLACK));
    boxed(m, [-0.3, 0.0, 1.22], [0.66, 0.7, 0.1], paint(RED));
    let stack = [
        (0.06, 0.7),
        (0.06, 1.05),
        (0.085, 1.07),
        (0.085, 1.14),
        (0.0, 1.14),
    ];
    m.turned(Vec3::X * 0.16, &stack.map(Vec2::from), paint(BLACK));
}
