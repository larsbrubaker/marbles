//! Steel track drawn (`steel` has its shape): a riveted plate with the magnet's lines on it, its
//! bars, the painted blocks it is built on, and the horseshoe magnets that stand by it.

use gfg_scene::srgb;
use gfg_toy::mesh::{frame, At};
use gfg_toy::{Material, Mesh};
use glam::{Vec2, Vec3};

use crate::course::Look;
use crate::look::{brass, paint, wood, FLOOR, FROM, RED, YELLOW};
use crate::steel::{Section, Steel, LIP_HIGH};

const PLATE: u32 = 0x8C9AAB;
/// How thick the plate is, and the blocks under it.
const THICK: f32 = 0.1;
const BLOCK: f32 = 0.46;

type Paint = (Material, Vec3);

/// A bar with a flat-sided section, bent along `parts`: `across` and `high` are where it begins
/// and ends to the left of the middle and out of the surface.
fn sweep(m: &mut Mesh, parts: &[Section], across: Vec2, high: Vec2, look: Paint) {
    let at = |s: &Section, off: f32, up: f32| s.at + s.side * off + s.up * up;
    // A line is only its top.
    let line = high.y - high.x < 0.01;
    // Each face: the two corners it runs between, and which way it looks.
    let faces = [
        ([(across.x, high.y), (across.y, high.y)], Vec2::Y),
        ([(across.y, high.y), (across.y, high.x)], Vec2::X),
        ([(across.y, high.x), (across.x, high.x)], Vec2::NEG_Y),
        ([(across.x, high.x), (across.x, high.y)], Vec2::NEG_X),
    ];
    for (corners, way) in faces.into_iter().take(if line { 1 } else { 4 }) {
        let mut run = 0.0;
        let first = m.vertices.len() as u32;
        for (i, s) in parts.iter().enumerate() {
            if i > 0 {
                run += s.at.distance(parts[i - 1].at);
            }
            let normal = s.side * way.x + s.up * way.y;
            for (off, up) in corners {
                m.vertex(at(s, off, up), normal, Vec3::new(run, off, up), look);
            }
        }
        for i in 0..parts.len() as u32 - 1 {
            let a = first + i * 2;
            m.indices.extend([a, a + 2, a + 3, a, a + 3, a + 1]);
        }
    }
    let (Some(start), Some(end), false) = (parts.first(), parts.last(), line) else {
        return;
    };
    for (s, sign) in [(start, -1.0), (end, 1.0)] {
        let normal = s.side.cross(s.up) * sign;
        let first = m.vertices.len() as u32;
        for (off, up) in [
            (across.x, high.x),
            (across.y, high.x),
            (across.y, high.y),
            (across.x, high.y),
        ] {
            m.vertex(at(s, off, up), normal, Vec3::new(0.0, off, up), look);
        }
        let order = if sign > 0.0 {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        m.indices.extend(order.map(|k| first + k));
    }
}

/// The stretches of it, each about `long`, as runs of sections that share their ends.
fn runs(parts: &[Section], long: f32) -> Vec<&[Section]> {
    let (mut out, mut from, mut run) = (Vec::new(), 0, 0.0);
    for i in 1..parts.len() {
        run += parts[i].at.distance(parts[i - 1].at);
        if run >= long || i + 1 == parts.len() {
            out.push(&parts[from..=i]);
            (from, run) = (i, 0.0);
        }
    }
    out
}

pub(crate) fn steel(m: &mut Mesh, s: &Steel, look: &Look) {
    let half = s.wide / 2.0;
    let plate = (Material::Metal, srgb(PLATE));
    for part in stretches(&s.parts) {
        if hides(&part[part.len() / 2]) {
            ladder(m, part, half, plate);
        } else {
            solid(m, part, s.wide, look);
        }
    }
    if s.lipped {
        lips(m, s);
    }
    if let Some(at) = s.magnet() {
        magnet(m, at, s.heading);
    }
}

/// Whether the camera sees its back, so that whatever rolls there would be lost behind it.
fn hides(s: &Section) -> bool {
    s.up.dot(FROM.normalize()) < -0.16
}

/// Cut where it starts and stops hiding what is on it, each sharing its end with the next.
fn stretches(parts: &[Section]) -> Vec<&[Section]> {
    let (mut out, mut from) = (Vec::new(), 0);
    for i in 1..parts.len() {
        let last = i + 1 == parts.len();
        // A piece or two is not worth a change.
        if last || (i - from > 3 && hides(&parts[i]) != hides(&parts[i - 1])) {
            out.push(&parts[from..=i]);
            from = i;
        }
    }
    out
}

/// Two beams and rungs, to be seen through.
fn ladder(m: &mut Mesh, parts: &[Section], half: f32, plate: Paint) {
    for side in [-1.0f32, 1.0] {
        let edges = [side * half, side * (half - 0.2)];
        let across = Vec2::new(edges[0].min(edges[1]), edges[0].max(edges[1]));
        sweep(m, parts, across, Vec2::new(-0.2, 0.0), plate);
    }
    for run in runs(parts, 0.36) {
        let turn = Steel::turn(&run[0], &run[1]);
        let at = run[0].at - run[0].up * 0.05;
        let size = Vec3::new(0.08, half * 2.0 - 0.3, 0.09);
        m.rounded_box(At::new(at, turn), size, 0.02, plate);
    }
}

fn solid(m: &mut Mesh, parts: &[Section], wide: f32, look: &Look) {
    let half = wide / 2.0;
    let plate = (Material::Metal, srgb(PLATE));
    for run in runs(parts, 1.6) {
        sweep(
            m,
            run,
            Vec2::new(-half, half),
            Vec2::new(-THICK, 0.0),
            plate,
        );
        // A seam across, and a rivet by each edge.
        let a = run[0];
        let turn = Steel::turn(&run[0], &run[1]);
        m.rounded_box(
            At::new(a.at, turn),
            Vec3::new(0.035, wide - 0.02, 0.008),
            0.003,
            (Material::Metal, srgb(0x4A5563)),
        );
        let b = run[run.len() / 2];
        for side in [-1.0f32, 1.0] {
            let rivet = [(0.055, 0.0), (0.045, 0.02), (0.0, 0.03)].map(Vec2::from);
            let at = b.at + b.side * side * (half - 0.2);
            m.turned(At::new(at, turn), &rivet, plate);
        }
    }
    // The magnet's lines, in dashes.
    let line = (Material::Lacquer, srgb(0xDCE6F2));
    for off in [-0.45f32, -0.18, 0.18, 0.45] {
        let off = off * half;
        for (i, run) in runs(parts, 0.34).into_iter().enumerate() {
            if (i + usize::from(off.abs() > 0.3)) % 2 == 0 {
                let across = Vec2::new(off - 0.014, off + 0.014);
                sweep(m, run, across, Vec2::new(0.0, 0.004), line);
            }
        }
    }
    // What it is built on.
    for (i, run) in runs(parts, 1.5).into_iter().enumerate() {
        let look = match i % 4 {
            0 => paint(look.blocks[0]),
            1 => wood(),
            2 => paint(look.blocks[1]),
            _ => paint(look.blocks[2]),
        };
        let across = Vec2::new(-half + 0.12, half - 0.12);
        sweep(m, run, across, Vec2::new(-BLOCK, -THICK), look);
    }
}

/// A brass bar along each side on short posts.
fn lips(m: &mut Mesh, s: &Steel) {
    let high = LIP_HIGH - 0.05;
    for side in [-1.0f32, 1.0] {
        let foot = |s: &Section, wide: f32| s.at + s.side * side * (wide / 2.0 - 0.05);
        let mut bar: Vec<Vec3> = (s.parts.iter())
            .map(|p| foot(p, s.wide) + p.up * high)
            .collect();
        let last = s.parts.len() - 1;
        bar.insert(0, foot(&s.parts[0], s.wide) - Vec3::Z * 0.05);
        bar.push(foot(&s.parts[last], s.wide) - Vec3::Z * 0.05);
        m.tube(&bar, 0.055, 0.0, brass());
        for run in runs(&s.parts, 1.2) {
            let p = &run[0];
            let at = foot(p, s.wide);
            m.tube(&[at - p.up * 0.04, at + p.up * high], 0.036, 0.0, brass());
        }
    }
}

/// A red horseshoe with steel ends, on a painted block that stands on the floor.
fn magnet(m: &mut Mesh, at: Vec3, heading: Vec2) {
    let along = heading.abs().extend(0.0);
    let (r, thick) = (0.95, 0.5);
    // The bow is on top, its ends down.
    let turn = frame(along);
    let bow: Vec<Section> = (0..=14)
        .map(|i| {
            let a = i as f32 / 14.0 * std::f32::consts::PI;
            let out = turn * Vec3::new(-a.cos(), 0.0, a.sin());
            Section {
                at: at + Vec3::Z * 1.0 + out * r,
                side: turn * Vec3::Y,
                up: out,
            }
        })
        .collect();
    let wide = Vec2::splat(thick / 2.0) * Vec2::new(-1.0, 1.0);
    sweep(m, &bow, wide, wide, paint(RED));
    for x in [-r, r] {
        let leg = |z: f32| at + turn * Vec3::X * x + Vec3::Z * z;
        let size = |z: f32| Vec3::new(thick, thick, z);
        m.rounded_box(At::new(leg(0.78), turn), size(0.5), 0.03, paint(RED));
        let tip = (Material::Lacquer, srgb(0xD5DDE6));
        m.rounded_box(At::new(leg(0.3), turn), size(0.5), 0.03, tip);
    }
    let shelf = Vec3::new(2.9, 1.0, 0.22);
    m.rounded_box(
        At::new(at - Vec3::Z * 0.06, turn),
        shelf,
        0.05,
        paint(YELLOW),
    );
    let tall = at.z - 0.17 - FLOOR;
    let foot = at.with_z(FLOOR + tall / 2.0);
    let post = Vec3::new(1.3, 0.8, tall);
    m.rounded_box(At::new(foot, turn), post, 0.05, wood());
}
