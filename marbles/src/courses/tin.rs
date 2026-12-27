//! Tin Works: the floor moves. Belts carry you or hold you back, a bar sweeps the first landing, a
//! platform shuttles over the gap, and two hammers keep different beats.

use glam::Vec2;

use crate::course::*;

pub fn course() -> Course {
    let start = deck(0.0, 0.0, 9.0, 6.0, 6.0);
    let landing = deck(0.0, 10.5, 8.0, 5.0, 5.0);
    let north = deck(0.0, 19.5, 7.75, 4.0, 4.0);
    let far = deck(13.0, 19.5, 7.5, 4.0, 4.0);
    let meet = deck(13.0, 10.5, 7.5, 5.0, 5.0);
    let low = deck(13.0, -1.2, 5.5, 4.4, 4.4);
    let end = deck(13.0, -12.1, 4.5, 6.4, 6.2);
    let belt = |x: f32, y: f32| Surface::Belt(Vec2::new(x, y));
    let railed = [
        ramp(p(0.0, 3.0, 9.0), p(0.0, 8.0, 8.0), 3.0, Kind::Ramp).on(belt(0.0, 3.0)),
        ramp(p(0.0, 13.0, 8.0), p(0.0, 17.5, 7.75), 3.0, Kind::Ramp),
        // This one runs against you: the price of the safe way.
        ramp(p(2.0, 19.5, 7.75), p(11.0, 19.5, 7.5), 3.0, Kind::Ramp).on(belt(-2.4, 0.0)),
        ramp(p(13.0, 17.5, 7.5), p(13.0, 13.0, 7.5), 3.0, Kind::Ramp),
        ramp(p(13.0, 8.0, 7.5), p(13.0, 1.0, 5.5), 4.0, Kind::Ramp),
        ramp(p(13.0, -3.4, 5.5), p(13.0, -9.0, 4.5), 3.0, Kind::Ramp).on(belt(0.0, -4.0)),
    ];
    let mut rails: Vec<Rail> = railed.iter().flat_map(both_sides).collect();
    let mut round = |deck: &Road, gaps: &[(Side, f32, f32)]| rails.extend(fence(deck, gaps));
    round(&start, &[(Side::North, 0.0, 3.0)]);
    round(
        &landing,
        &[
            (Side::South, 0.0, 3.0),
            (Side::North, 0.0, 3.0),
            (Side::East, 10.5, 2.6),
        ],
    );
    round(&north, &[(Side::South, 0.0, 3.0), (Side::East, 19.5, 3.0)]);
    round(&far, &[(Side::West, 19.5, 3.0), (Side::South, 13.0, 3.0)]);
    round(
        &meet,
        &[
            (Side::North, 13.0, 3.0),
            (Side::West, 10.5, 2.6),
            (Side::South, 13.0, 4.0),
        ],
    );
    round(&low, &[(Side::North, 13.0, 4.0), (Side::South, 13.0, 3.0)]);
    round(&end, &[(Side::North, 13.0, 3.0)]);
    let decks = [start, landing, north, far, meet, low, end];
    let hammer = |y: f32, z: f32, ticks: u32| Toy::Hammer {
        axle: p(13.0, y, z + HAMMER_OVER),
        ticks,
        phase: 0,
        side: true,
    };
    Course {
        map: Map::Tin,
        roads: decks.iter().chain(&railed).copied().collect(),
        steels: Vec::new(),
        rails,
        pegs: Vec::new(),
        checkpoints: vec![
            whole(&start),
            // In the corner on the way in: the sweeper has the middle.
            Checkpoint {
                at: p(-1.9, 8.6, 8.0),
                ..whole(&landing)
            },
            whole(&far),
            whole(&meet),
            whole(&low),
        ],
        ring: p(13.0, -13.0, 5.85),
        toys: vec![
            Toy::Sweeper {
                at: p(0.0, 10.5, 8.0),
                arm: 1.75,
                ticks: 260,
            },
            Toy::Shuttle {
                a: p(3.8, 10.5, 8.0),
                b: p(9.2, 10.5, 7.5),
                half: Vec2::new(1.3, 1.3),
                ticks: 480,
            },
            hammer(5.8, 6.87, 150),
            hammer(2.6, 5.96, 120),
            // A bird over each of the ways down that has nothing else on it.
            Toy::Bird {
                at: p(0.4, 15.3, 7.87),
                from: Vec2::X,
                ticks: 130,
                phase: 0,
            },
            Toy::Bird {
                at: p(13.4, -6.2, 5.0),
                from: Vec2::X,
                ticks: 110,
                phase: 60,
            },
        ],
        bridges: Vec::new(),
        gears: vec![p(6.6, 15.2, 6.2)],
        lines: vec![SAFE, BOLD],
        look: Look {
            top: Top::Tin,
            blocks: [0x2F6BEA, 0xF7B512, 0xE4572E],
            back: 0x2A9D9A,
        },
    }
}

const SAFE: Line = &[
    (0.0, 3.0, 3.0),
    (0.0, 7.6, 4.0),
    (-1.9, 8.8, 3.0),
    (-2.0, 10.8, 3.5),
    (-1.0, 12.6, 3.5),
    (0.0, 14.0, 4.0),
    (0.0, 19.3, 2.5),
    (2.5, 19.5, 5.0),
    (12.8, 19.5, 2.5),
    (13.0, 17.0, 4.0),
    (13.0, 9.0, 4.0),
    (13.0, 0.0, 5.0),
    (13.0, -3.4, 4.0),
    (13.0, -14.0, 4.0),
];
/// Whoever takes the platform has to wait for it: at the fifth point, and again to step off.
const BOLD: Line = &[
    (0.0, 3.0, 3.0),
    (0.0, 7.6, 4.0),
    (1.9, 8.7, 2.5),
    (2.0, 10.5, 2.0),
    (3.8, 10.5, 2.0),
    (11.6, 10.5, 2.0),
    (13.0, 9.0, 3.0),
    (13.0, 0.0, 5.0),
    (13.0, -3.4, 4.0),
    (13.0, -14.0, 4.0),
];
