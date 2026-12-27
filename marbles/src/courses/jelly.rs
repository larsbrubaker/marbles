//! Jelly Pier: jelly throws you, always as high, so where you land is all in how fast you came.
//! Hop three pads over the water or walk round the pier; then one jump nobody can skip.

use crate::course::*;

pub fn course() -> Course {
    let start = deck(0.0, 0.0, 8.0, 6.0, 6.0);
    let fork = deck(10.0, 0.0, 7.2, 4.0, 4.0);
    let round_it = deck(19.0, 0.0, 6.8, 4.0, 4.0);
    let long = deck(14.5, 13.0, 6.2, 13.0, 4.0);
    let landing = deck(-4.7, 13.0, 5.0, 5.0, 5.0);
    let end = deck(-4.7, 0.9, 4.2, 6.4, 6.2);
    let pad =
        |x: f32, y: f32, z: f32, long: f32, wide: f32| deck(x, y, z, long, wide).on(Surface::Jelly);
    // A marble is thrown from a pad's near edge and flies for about 0.85 s: each hop of the three
    // wants 4 m/s, and the last jump 5 or more.
    let pads = [
        pad(10.0, 3.3, 7.2, 2.6, 2.6),
        pad(10.0, 6.6, 6.9, 2.6, 2.6),
        pad(10.0, 9.4, 6.55, 2.6, 2.4),
        pad(1.2, 13.0, 5.6, 1.6, 3.0),
    ];
    let railed = [
        ramp(p(3.0, 0.0, 8.0), p(8.0, 0.0, 7.2), 3.0, Kind::Ramp),
        ramp(p(12.0, 0.0, 7.2), p(17.0, 0.0, 6.8), 2.6, Kind::Ramp),
        ramp(p(19.0, 2.0, 6.8), p(19.0, 11.0, 6.2), 2.6, Kind::Ramp),
        ramp(p(8.0, 13.0, 6.2), p(2.0, 13.0, 5.6), 3.0, Kind::Ramp),
        ramp(p(-4.7, 10.5, 5.0), p(-4.7, 4.0, 4.2), 3.0, Kind::Ramp),
    ];
    let mut rails: Vec<Rail> = railed.iter().flat_map(both_sides).collect();
    let mut round = |deck: &Road, gaps: &[(Side, f32, f32)]| rails.extend(fence(deck, gaps));
    round(&start, &[(Side::East, 0.0, 3.0)]);
    round(
        &fork,
        &[
            (Side::West, 0.0, 3.0),
            (Side::North, 10.0, 2.6),
            (Side::East, 0.0, 2.6),
        ],
    );
    round(
        &round_it,
        &[(Side::West, 0.0, 2.6), (Side::North, 19.0, 2.6)],
    );
    round(
        &long,
        &[
            (Side::South, 19.0, 2.6),
            (Side::South, 10.0, 4.0),
            (Side::West, 13.0, 3.0),
        ],
    );
    round(
        &landing,
        &[(Side::East, 13.0, 5.0), (Side::South, -4.7, 3.0)],
    );
    round(&end, &[(Side::North, -4.7, 3.0)]);
    let decks = [start, fork, round_it, long, landing, end];
    Course {
        map: Map::Jelly,
        roads: (decks.iter().chain(&railed).chain(&pads))
            .copied()
            .collect(),
        steels: Vec::new(),
        rails,
        pegs: Vec::new(),
        checkpoints: [start, fork, long, landing].iter().map(whole).collect(),
        ring: p(-4.7, 0.0, 5.55),
        toys: Vec::new(),
        bridges: Vec::new(),
        gears: Vec::new(),
        lines: vec![SAFE, BOLD],
        look: Look {
            top: Top::Maple,
            blocks: [0xF05FA8, 0xFFC21A, 0x2F6BEA],
            back: 0x2C7FC4,
        },
    }
}

const SAFE: Line = &[
    (3.0, 0.0, 3.0),
    (9.5, 0.0, 3.0),
    (12.5, 0.0, 3.5),
    (18.8, 0.0, 2.5),
    (19.0, 2.5, 3.5),
    (19.0, 12.6, 2.5),
    (16.0, 13.0, 4.0),
    (3.0, 13.0, 6.0),
    (-3.5, 13.0, 6.0),
    (-4.7, 11.0, 2.5),
    (-4.7, -1.0, 4.0),
];
const BOLD: Line = &[
    (3.0, 0.0, 3.0),
    (9.2, 0.0, 2.5),
    (10.0, -0.9, 2.0),
    (10.0, 2.4, 4.2),
    (10.0, 12.4, 4.0),
    (9.4, 13.0, 3.0),
    (3.0, 13.0, 6.0),
    (-3.5, 13.0, 6.0),
    (-4.7, 11.0, 2.5),
    (-4.7, -1.0, 4.0),
];
