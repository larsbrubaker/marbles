//! Timber Run, the first course: wood grips, and every idea is met once. The layout is the design
//! plan's (its Blender source is GreatFriendsGames/Docs/marbles/source/first-course.py), adjusted
//! so that roads meet edge to edge.
//!
//! The rope bridge is one smooth sagging road here; its planks are only drawn. It does not sway.

use glam::Vec3;

use crate::course::*;

const BRIDGE_PIECES: u32 = 15;

/// The bridge's surface `t` of the way across (0 to 1): a rope's sag and a gentle fall. The sag
/// is a parabola, not a sine, so every machine computes the same heights.
pub fn bridge(t: f32) -> Vec3 {
    let (y0, y1) = (11.8, 4.6);
    p(
        -6.2,
        y0 + (y1 - y0) * t,
        2.3 - 2.0 * t * (1.0 - t) - 0.3 * t,
    )
}

pub fn course() -> Course {
    let mut roads = vec![
        // The start.
        deck(0.0, 0.0, 8.0, 6.0, 6.0),
        ramp(p(3.0, 0.0, 8.0), p(9.0, 0.0, 6.0), 3.0, Kind::Ramp),
        // The fork: the plank straight on, the safe road round the outside.
        deck(11.0, 0.0, 6.0, 4.0, 4.0),
        ramp(p(11.0, 2.0, 6.0), p(11.0, 11.8, 5.0), 0.75, Kind::Plank),
        deck(15.5, 0.0, 6.0, 5.0, 3.6),
        ramp(p(16.5, 1.8, 6.0), p(16.5, 12.1, 5.0), 2.8, Kind::Ramp),
        deck(16.0, 13.8, 5.0, 4.0, 3.4),
        // Under the hammer.
        deck(11.0, 14.0, 5.0, 6.0, 4.4),
        ramp(p(8.0, 14.0, 5.0), p(1.0, 14.0, 3.0), 4.0, Kind::Ramp),
        deck(-0.65, 14.0, 3.0, 3.3, 4.0),
        // Past the gap.
        deck(-6.2, 14.0, 2.3, 4.2, 4.4),
        // The finish.
        deck(-6.2, 1.5, 2.0, 6.4, 6.2),
    ];
    for i in 0..BRIDGE_PIECES {
        let at = |k: u32| bridge(k as f32 / BRIDGE_PIECES as f32);
        roads.push(ramp(at(i), at(i + 1), BRIDGE_WIDE, Kind::Bridge));
    }
    let mut rails = Vec::new();
    let mut line = |points: &[Vec3]| {
        rails.extend(points.windows(2).map(|w| Rail { a: w[0], b: w[1] }));
    };
    // The start: closed but for the ramp.
    line(&[
        p(2.95, 1.55, 8.0),
        p(2.95, 2.95, 8.0),
        p(-2.95, 2.95, 8.0),
        p(-2.95, -2.95, 8.0),
        p(2.95, -2.95, 8.0),
        p(2.95, -1.55, 8.0),
    ]);
    line(&[p(3.0, -1.45, 8.0), p(9.0, -1.45, 6.0)]);
    // The outside of the first corner and of the safe road.
    line(&[p(9.0, -1.75, 6.0), p(17.95, -1.75, 6.0), p(17.95, 1.8, 6.0)]);
    line(&[p(17.95, 1.8, 6.0), p(17.95, 12.1, 5.0)]);
    line(&[
        p(17.95, 12.1, 5.0),
        p(17.95, 15.45, 5.0),
        p(14.0, 15.45, 5.0),
    ]);
    // The peg ramp.
    line(&[p(8.0, 15.95, 5.0), p(1.0, 15.95, 3.0)]);
    line(&[p(8.0, 12.05, 5.0), p(1.0, 12.05, 3.0)]);
    // Past the gap: open where the marble lands and where the bridge leaves.
    line(&[
        p(-7.25, 11.85, 2.3),
        p(-8.25, 11.85, 2.3),
        p(-8.25, 16.15, 2.3),
        p(-4.15, 16.15, 2.3),
    ]);
    // The finish.
    line(&[
        p(-5.1, 4.55, 2.0),
        p(-3.05, 4.55, 2.0),
        p(-3.05, -1.55, 2.0),
        p(-9.35, -1.55, 2.0),
        p(-9.35, 4.55, 2.0),
        p(-7.3, 4.55, 2.0),
    ]);
    // A marble fits between any two pegs and between each and the rail, so none can hold it.
    let pegs = [
        (6.6, 13.2),
        (6.6, 14.8),
        (5.0, 14.0),
        (3.4, 13.2),
        (3.4, 14.8),
    ]
    .iter()
    .map(|&(x, y)| p(x, y, 3.0 + (x - 1.0) * 2.0 / 7.0))
    .collect::<Vec<Vec3>>();
    let checkpoints = vec![
        Checkpoint {
            at: p(-1.0, 0.0, 8.0),
            half: [2.0, 3.0],
        },
        Checkpoint {
            at: p(11.0, 0.0, 6.0),
            half: [2.0, 2.0],
        },
        // The south end of the landing deck, off the hammer's line.
        Checkpoint {
            at: p(12.8, 15.4, 5.0),
            half: [4.8, 3.6],
        },
        Checkpoint {
            at: p(-0.2, 14.0, 3.0),
            half: [1.3, 2.0],
        },
        Checkpoint {
            at: p(-6.2, 14.0, 2.3),
            half: [2.1, 2.2],
        },
    ];
    Course {
        map: Map::Timber,
        roads,
        rails,
        pegs: pegs.into_iter().map(Peg::wood).collect(),
        checkpoints,
        ring: p(-6.2, 0.6, 3.35),
        toys: vec![Toy::Hammer {
            axle: p(11.0, 14.0, 8.3),
            ticks: 156,
            phase: 0,
            side: false,
        }],
        bridge: Some(bridge),
        gears: vec![p(5.6, 6.6, 3.4)],
        lines: vec![SAFE, PLANK],
        look: Look {
            top: Top::Maple,
            blocks: [0xD9302B, 0x118C86, 0xF7B512],
            back: 0xF4574B,
        },
    }
}

const SAFE: Line = &[
    (2.0, 0.0, 3.0),
    (9.0, 0.0, 4.5),
    (16.3, 0.0, 3.0),
    (16.5, 11.5, 4.0),
    (16.0, 14.6, 2.5),
    (12.6, 15.3, 3.0),
    (9.2, 15.2, 3.0),
    (8.0, 14.0, 2.5),
    (6.6, 14.0, 2.0),
    (5.8, 13.2, 1.5),
    (4.6, 13.1, 1.5),
    (3.4, 14.0, 2.0),
    (1.0, 14.0, 5.0),
    (-3.0, 14.0, 7.5),
    (-5.6, 14.0, 2.0),
    (-6.2, 12.4, 2.0),
    (-6.2, 4.6, 3.0),
    (-6.2, -0.5, 3.0),
];
const PLANK: Line = &[
    (2.0, 0.0, 3.0),
    (9.0, 0.0, 3.0),
    (11.0, 0.6, 1.2),
    (11.0, 2.5, 1.5),
    (11.0, 7.0, 2.2),
    (11.0, 12.2, 2.2),
    (12.6, 15.3, 3.0),
    (9.2, 15.2, 3.0),
    (8.0, 14.0, 2.5),
    (6.6, 14.0, 2.0),
    (5.8, 13.2, 1.5),
    (4.6, 13.1, 1.5),
    (3.4, 14.0, 2.0),
    (1.0, 14.0, 5.0),
    (-3.0, 14.0, 7.5),
    (-5.6, 14.0, 2.0),
    (-6.2, 12.4, 2.0),
    (-6.2, 4.6, 3.0),
    (-6.2, -0.5, 3.0),
];
