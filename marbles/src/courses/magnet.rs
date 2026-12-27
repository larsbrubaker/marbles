//! Magnet Loop: down changes. A loop to begin with, a road up on its side, then straight down a
//! wall or the long way round it, and another loop to finish.

use crate::course::*;
use crate::steel::Steel;
use glam::{Vec2, Vec3};

pub fn course() -> Course {
    let start = deck(0.0, 0.0, 8.0, 6.0, 6.0);
    let first = Steel::from(p(3.0, 0.0, 8.0), Vec2::X)
        .on(1.6, 0.0)
        .round()
        .on(3.2, 0.5);
    let out = first.to();
    let corner = deck(out.x + 2.2, out.y, out.z, 4.4, 4.4);
    let side = Steel::from(p(corner.a.x + 2.2, out.y + 2.2, out.z), Vec2::Y)
        .on(0.8, 0.0)
        .wall(4.0)
        .on(0.8, 0.4);
    let top = side.to();
    // The steel goes over its near edge, the maple by its far one.
    let head = deck(top.x, top.y + 3.2, top.z, 4.4, 6.4);
    let (west, near, far) = (top.x - 2.2, top.y + 1.7, top.y + 4.9);
    let mut down = Steel::from(p(west, near, top.z), Vec2::NEG_X)
        .on(1.0, 0.0)
        .stand(-4.0)
        .on(1.0, 0.0);
    (down.lipped, down.wide) = (false, 1.5);
    let foot = down.to();
    let slope = ramp(
        p(west, far, top.z),
        p(west - 12.0, far, foot.z),
        2.8,
        Kind::Ramp,
    );
    let low = foot.x - slope.b.x;
    let landing = deck(foot.x - low / 2.0, near, foot.z, low, 3.4);
    let meet = deck(slope.b.x - 2.0, near + 1.45, foot.z, 4.0, 6.3);
    let south = meet.a.y - 3.15;
    let last = Steel::from(p(meet.a.x + 2.0, south, foot.z), Vec2::NEG_Y)
        .on(0.8, 0.0)
        .round()
        .on(0.8, 0.2);
    let into = last.to();
    let end = deck(into.x, into.y - 3.1, into.z, 6.4, 6.2);
    let mut rails: Vec<Rail> = both_sides(&slope).to_vec();
    let mut round = |deck: &Road, gaps: &[(Side, f32, f32)]| rails.extend(fence(deck, gaps));
    round(&start, &[(Side::East, 0.0, 1.8)]);
    round(
        &corner,
        &[(Side::West, out.y, 1.8), (Side::North, top.x, 1.8)],
    );
    round(
        &head,
        &[
            (Side::South, top.x, 1.8),
            (Side::West, near, 1.5),
            (Side::West, far, 2.8),
        ],
    );
    round(
        &landing,
        &[(Side::East, near, 1.5), (Side::West, near, 3.4)],
    );
    round(
        &meet,
        &[
            (Side::East, near, 3.4),
            (Side::East, far, 2.8),
            (Side::South, meet.a.x + 2.0, 1.8),
        ],
    );
    round(&end, &[(Side::North, into.x, 1.8)]);
    let middle = |r: &Road| (r.a + r.b) / 2.0;
    let line = |points: &[(Vec3, f32)]| -> Line {
        let points: Vec<_> = points.iter().map(|(p, v)| (p.x, p.y, *v)).collect();
        Box::leak(points.into_boxed_slice())
    };
    let ring = middle(&end) + p(0.0, -0.9, RING_OVER);
    let before = [
        (p(2.4, 0.0, 0.0), 3.0),
        (out, 4.0),
        (middle(&corner), 2.5),
        (p(top.x, corner.a.y + 2.4, 0.0), 2.5),
        (top, 4.0),
    ];
    let after = [
        (middle(&meet).with_y(near), 2.5),
        (p(into.x + 2.7, south, 0.0), 2.5),
        (into, 4.0),
        (ring - Vec3::Y, 3.0),
    ];
    let long = [(p(top.x, far, 0.0), 2.5), (slope.a, 2.5), (slope.b, 3.0)];
    let bold = [
        (p(top.x, near, 0.0), 2.5),
        (p(west, near, 0.0), 2.5),
        (foot, 4.0),
    ];
    Course {
        map: Map::Magnet,
        checkpoints: [start, corner, head, meet].iter().map(whole).collect(),
        roads: vec![start, corner, head, slope, landing, meet, end],
        steels: vec![first, side, down, last],
        rails,
        pegs: Vec::new(),
        ring,
        toys: Vec::new(),
        bridges: Vec::new(),
        gears: Vec::new(),
        lines: vec![
            line(&[&before[..], &long, &after].concat()),
            line(&[&before[..], &bold, &after].concat()),
        ],
        look: Look {
            top: Top::Maple,
            blocks: [0xE02B2B, 0xFFC21A, 0x12908A],
            back: 0x2A1C8C,
        },
    }
}
