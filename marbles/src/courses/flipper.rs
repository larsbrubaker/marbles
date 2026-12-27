//! Flipper Alley: everything bounces you. Two sloping tables of bumpers, with flippers at the foot
//! of each that bat whoever is late, and a plank off the first table's side.

use crate::course::*;

/// A point of a table: its road's height there.
fn on(table: &Road, x: f32, y: f32) -> glam::Vec3 {
    table.nearest(glam::Vec2::new(x, y))
}

pub fn course() -> Course {
    let start = deck(0.0, 0.0, 8.0, 6.0, 6.0);
    let foot = deck(22.5, 0.0, 5.0, 5.0, 9.0);
    let turn = deck(21.0, 13.2, 4.2, 8.0, 7.0);
    let well = deck(-5.0, 13.2, 1.6, 6.0, 7.0);
    let end = deck(-6.5, 1.9, 1.0, 6.4, 6.2);
    let first = ramp(p(8.0, 0.0, 7.0), p(20.0, 0.0, 5.0), 9.0, Kind::Ramp);
    let second = ramp(p(17.0, 13.2, 4.2), p(-2.0, 13.2, 1.6), 7.0, Kind::Ramp);
    let railed = [
        ramp(p(3.0, 0.0, 8.0), p(8.0, 0.0, 7.0), 3.0, Kind::Ramp),
        ramp(p(22.5, 4.5, 5.0), p(22.5, 9.7, 4.2), 3.0, Kind::Ramp),
        ramp(p(-6.5, 9.7, 1.6), p(-6.5, 5.0, 1.0), 3.0, Kind::Ramp),
    ];
    let plank = ramp(on(&first, 18.0, 4.5), p(18.0, 9.7, 4.2), 0.9, Kind::Plank);
    let mut rails: Vec<Rail> = railed.iter().flat_map(both_sides).collect();
    rails.extend(both_sides(&second));
    // The first table: open to the plank, and at its head but for the way in.
    let line = |a: glam::Vec3, b: glam::Vec3| Rail { a, b };
    rails.extend([
        line(on(&first, 8.0, -4.45), on(&first, 20.0, -4.45)),
        line(on(&first, 8.0, 4.45), on(&first, 17.5, 4.45)),
        line(on(&first, 18.5, 4.45), on(&first, 20.0, 4.45)),
        line(on(&first, 8.05, -4.45), on(&first, 8.05, -1.5)),
        line(on(&first, 8.05, 1.5), on(&first, 8.05, 4.45)),
    ]);
    let mut round = |deck: &Road, gaps: &[(Side, f32, f32)]| rails.extend(fence(deck, gaps));
    round(&start, &[(Side::East, 0.0, 3.0)]);
    round(&foot, &[(Side::West, 0.0, 9.0), (Side::North, 22.5, 3.0)]);
    round(
        &turn,
        &[
            (Side::South, 22.5, 3.0),
            (Side::South, 18.0, 1.0),
            (Side::West, 13.2, 7.0),
        ],
    );
    round(&well, &[(Side::East, 13.2, 7.0), (Side::South, -6.5, 3.0)]);
    round(&end, &[(Side::North, -6.5, 3.0)]);
    let bumpers = [
        (&first, 11.0, 0.0),
        (&first, 12.6, 2.3),
        (&first, 12.6, -2.3),
        (&first, 14.6, 0.6),
        (&first, 16.2, -2.6),
        (&second, 13.5, 14.8),
        (&second, 11.5, 12.2),
        (&second, 9.0, 14.6),
        (&second, 6.6, 12.4),
        (&second, 4.0, 14.4),
    ];
    let bat = |at, rest: f32, swing: f32, phase| Toy::Flipper {
        at,
        long: 1.7,
        rest,
        swing,
        ticks: 110,
        phase,
    };
    let decks = [start, foot, turn, well, end];
    Course {
        map: Map::Flipper,
        roads: (decks.iter().chain(&railed))
            .chain(&[first, second, plank])
            .copied()
            .collect(),
        steels: Vec::new(),
        rails,
        pegs: (bumpers.iter())
            .map(|(t, x, y)| Peg::bumper(on(t, *x, *y)))
            .collect(),
        checkpoints: [start, foot, turn, well].iter().map(whole).collect(),
        ring: p(-6.5, 1.0, 2.35),
        toys: vec![
            // Each rests down the table and bats across and back up it.
            bat(on(&first, 18.2, -3.2), 0.7, 1.5, 0),
            bat(on(&first, 18.2, 3.2), -0.7, -1.5, 55),
            bat(on(&second, 0.8, 16.0), -2.45, 1.4, 0),
            bat(on(&second, 0.8, 10.4), 2.45, -1.4, 55),
        ],
        bridges: Vec::new(),
        gears: Vec::new(),
        lines: vec![SAFE, BOLD],
        look: Look {
            top: Top::Enamel,
            blocks: [0xF05FA8, 0x12C9C4, 0xF7B512],
            back: 0x5B3FA8,
        },
    }
}

const SAFE: Line = &[
    (3.0, 0.0, 3.0),
    (8.2, 0.0, 4.0),
    (9.8, -1.2, 3.0),
    (12.0, -0.9, 3.0),
    (15.0, -0.9, 3.0),
    (18.0, 0.0, 4.0),
    (22.5, 0.5, 3.0),
    (22.5, 9.5, 4.0),
    (21.0, 13.2, 3.0),
    (16.0, 13.4, 3.5),
    (12.6, 13.6, 3.0),
    (9.6, 13.2, 3.0),
    (6.6, 13.8, 3.0),
    (3.4, 13.0, 3.5),
    (0.0, 13.2, 4.0),
    (-6.3, 12.6, 2.5),
    (-6.5, 9.0, 4.0),
    (-6.5, 0.0, 4.0),
];
const BOLD: Line = &[
    (3.0, 0.0, 3.0),
    (8.2, 0.0, 4.0),
    (9.8, 1.4, 3.0),
    (11.4, 3.6, 3.0),
    (16.8, 3.5, 2.5),
    (18.0, 4.0, 1.3),
    (18.0, 5.0, 1.8),
    (18.0, 10.0, 2.4),
    (18.0, 13.2, 2.5),
    (16.0, 13.4, 3.5),
    (12.6, 13.6, 3.0),
    (9.6, 13.2, 3.0),
    (6.6, 13.8, 3.0),
    (3.4, 13.0, 3.5),
    (0.0, 13.2, 4.0),
    (-6.3, 12.6, 2.5),
    (-6.5, 9.0, 4.0),
    (-6.5, 0.0, 4.0),
];
