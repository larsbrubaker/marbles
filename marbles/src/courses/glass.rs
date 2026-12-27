//! Glasshouse: glass slides. Nothing here moves but you, and what holds you is a wooden landing
//! at each corner; the bare glass between them has fewer rails the further you go.

use crate::course::*;

pub fn course() -> Course {
    let start = deck(0.0, 0.0, 8.0, 6.0, 6.0);
    let corner = deck(0.0, 11.5, 7.0, 5.0, 5.0);
    let fork = deck(11.0, 11.5, 6.4, 4.0, 4.0);
    let north = deck(11.0, 20.0, 5.9, 4.0, 4.0);
    let far = deck(20.0, 20.0, 5.4, 4.0, 4.0);
    let meet = deck(20.0, 11.5, 5.0, 4.0, 4.0);
    let low = deck(20.0, 1.0, 4.0, 4.0, 4.0);
    let end = deck(20.0, -9.1, 3.2, 6.4, 6.2);
    let glass = |a, b, wide| ramp(a, b, wide, Kind::Ramp).on(Surface::Glass);
    let railed = [
        glass(p(0.0, 3.0, 8.0), p(0.0, 9.0, 7.0), 3.0),
        glass(p(11.0, 13.5, 6.4), p(11.0, 18.0, 5.9), 3.0),
        glass(p(13.0, 20.0, 5.9), p(18.0, 20.0, 5.4), 3.0),
        glass(p(20.0, 18.0, 5.4), p(20.0, 13.5, 5.0), 3.0),
        glass(p(20.0, 9.5, 5.0), p(20.0, 3.0, 4.0), 4.0),
    ];
    let bare = [
        glass(p(2.5, 11.5, 7.0), p(9.0, 11.5, 6.4), 3.0),
        glass(p(20.0, -1.0, 4.0), p(20.0, -6.0, 3.2), 2.4),
        // Straight across, one marble and a half wide.
        ramp(p(13.0, 11.5, 6.4), p(18.0, 11.5, 5.0), 1.1, Kind::Plank).on(Surface::Glass),
    ];
    let mut rails: Vec<Rail> = railed.iter().flat_map(both_sides).collect();
    let mut round = |deck: &Road, gaps: &[(Side, f32, f32)]| rails.extend(fence(deck, gaps));
    round(&start, &[(Side::North, 0.0, 3.0)]);
    round(&corner, &[(Side::South, 0.0, 3.0), (Side::East, 11.5, 3.0)]);
    round(
        &fork,
        &[
            (Side::West, 11.5, 3.0),
            (Side::North, 11.0, 3.0),
            (Side::East, 11.5, 1.2),
        ],
    );
    round(&north, &[(Side::South, 11.0, 3.0), (Side::East, 20.0, 3.0)]);
    round(&far, &[(Side::West, 20.0, 3.0), (Side::South, 20.0, 3.0)]);
    round(
        &meet,
        &[
            (Side::North, 20.0, 3.0),
            (Side::West, 11.5, 1.2),
            (Side::South, 20.0, 4.0),
        ],
    );
    round(&low, &[(Side::North, 20.0, 4.0), (Side::South, 20.0, 2.4)]);
    round(&end, &[(Side::North, 20.0, 2.4)]);
    let hall = railed[4];
    let pegs = [(19.0, 7.8), (21.0, 6.2), (19.0, 4.6)]
        .map(|(x, y)| Peg::wood(hall.nearest(glam::Vec2::new(x, y))));
    let decks = [start, corner, fork, north, far, meet, low, end];
    Course {
        map: Map::Glass,
        roads: (decks.iter().chain(&railed).chain(&bare))
            .copied()
            .collect(),
        steels: Vec::new(),
        rails,
        pegs: pegs.to_vec(),
        checkpoints: ([start, corner, fork, far, meet, low].iter())
            .map(whole)
            .collect(),
        ring: p(20.0, -10.0, 4.55),
        toys: Vec::new(),
        bridges: Vec::new(),
        gears: Vec::new(),
        lines: vec![SAFE, BOLD],
        look: Look {
            top: Top::Maple,
            blocks: [0x35B544, 0x9BE0D0, 0xF7B512],
            back: 0x3FA77A,
        },
    }
}

const SAFE: Line = &[
    (0.0, 3.0, 2.0),
    (0.0, 9.5, 2.0),
    (0.4, 11.4, 1.5),
    (3.0, 11.5, 2.0),
    (10.0, 11.5, 1.6),
    (11.0, 13.0, 1.8),
    (11.0, 18.5, 1.8),
    (11.4, 20.0, 1.5),
    (18.5, 20.0, 1.8),
    (20.0, 19.4, 1.5),
    (20.0, 13.0, 1.8),
    (20.0, 9.5, 1.8),
    (20.3, 7.8, 1.8),
    (19.6, 6.2, 1.8),
    (20.2, 4.6, 1.8),
    (20.0, 1.0, 1.5),
    (20.0, -6.0, 1.8),
    (20.0, -11.0, 2.5),
];
const BOLD: Line = &[
    (0.0, 3.0, 2.0),
    (0.0, 9.5, 2.0),
    (0.4, 11.4, 1.5),
    (3.0, 11.5, 2.0),
    (10.6, 11.5, 1.3),
    (12.6, 11.5, 1.6),
    (18.6, 11.5, 2.6),
    (20.0, 11.0, 1.5),
    (20.0, 9.5, 1.8),
    (20.3, 7.8, 1.8),
    (19.6, 6.2, 1.8),
    (20.2, 4.6, 1.8),
    (20.0, 1.0, 1.5),
    (20.0, -6.0, 1.8),
    (20.0, -11.0, 2.5),
];
