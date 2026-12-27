//! The Big One's hills: a road up the screen, zigzag, from a start deck to the cradle at the top.
//! Between climbs are flat decks where the big ball rests, and after some of them a gap: a
//! drawbridge for the ball, which stands shut, and a plank beside it for whoever runs ahead to the
//! button. `climb` plays on one and `climb_look` draws what moves on it.
//!
//! It goes toward +y and +x by turns, always away from the camera and up, so nothing hides what
//! is behind it.

use std::sync::OnceLock;

use glam::{Vec2, Vec3};

use crate::course::*;

/// The big ball's radius, and that of what rolls down at it.
pub const BIG_R: f32 = 1.1;
pub const LOG_R: f32 = 0.42;
/// How wide a climb is.
const ROAD: f32 = 4.4;
/// The side of a deck to rest on.
pub const REST: f32 = 6.4;
/// A drawbridge: how far it reaches, half its breadth, and how thick it is.
pub const GAP: f32 = 2.8;
pub const BOARD_HALF: f32 = 1.55;
pub const BOARD_THICK: f32 = 0.24;
const PLANK: f32 = 1.0;
/// From the middle of the road to the middle of the plank, and to the button.
const BESIDE: f32 = 2.15;
/// How long the deck across a gap is.
const ACROSS: f32 = 4.2;

/// Where the ball rests, and the way it comes in.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub middle: Vec3,
    pub way: Vec2,
}

/// A drawbridge at a rest's way out.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    /// The middle of the edge it is hinged at.
    pub hinge: Vec3,
    pub way: Vec2,
    pub button: Vec3,
}

/// A climb that things roll down: from its head, that way, to where its foot is.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    pub head: Vec3,
    pub foot: Vec3,
}

pub struct Hill {
    pub name: &'static str,
    /// Its roads and rails. It has no finish ring: `ring` is the cradle.
    pub course: Course,
    /// The start, every rest, and last the cradle.
    pub rests: Vec<Rest>,
    pub gates: Vec<Gate>,
    /// For each rest, which gate is at its way out.
    pub ways_out: Vec<Option<usize>>,
    /// For each rest but the last, what comes down the climb after it.
    pub slides: Vec<Option<Slide>>,
    /// What keeps the big ball on, too high for it to roll over; marbles roll through these.
    pub guards: Vec<Rail>,
}

enum Piece {
    /// So long and so high, and whether things roll down it.
    Climb(f32, f32, bool),
    /// The other way from here.
    Turn,
    Bridge,
}

use Piece::{Bridge, Climb, Turn};

const HILLS: [(&str, Map, &[Piece]); 3] = [
    (
        "THE BIG ONE",
        Map::Timber,
        &[
            Climb(8.0, 0.9, false),
            Bridge,
            Climb(8.0, 1.1, false),
            Turn,
            Climb(10.0, 1.5, true),
            Bridge,
            Climb(8.0, 1.1, false),
        ],
    ),
    (
        "BIG ONE TWO",
        Map::Tin,
        &[
            Climb(8.0, 1.1, false),
            Turn,
            Bridge,
            Climb(9.0, 1.3, true),
            Turn,
            Climb(9.0, 1.4, false),
            Bridge,
            Climb(11.0, 1.7, true),
            Turn,
            Climb(8.0, 1.2, false),
        ],
    ),
    (
        "BIG ONE THREE",
        Map::Flipper,
        &[
            Climb(9.0, 1.3, true),
            Bridge,
            Climb(8.0, 1.2, false),
            Turn,
            Climb(10.0, 1.6, true),
            Bridge,
            Climb(9.0, 1.3, false),
            Turn,
            Climb(11.0, 1.8, true),
            Bridge,
            Climb(9.0, 1.5, true),
        ],
    ),
];

pub fn many() -> usize {
    HILLS.len()
}

/// Hill `n`, from 0; the last for one there is not.
pub fn get(n: usize) -> &'static Hill {
    static ALL: [OnceLock<Hill>; HILLS.len()] = [const { OnceLock::new() }; HILLS.len()];
    let n = n.min(HILLS.len() - 1);
    ALL[n].get_or_init(|| {
        let (name, map, pieces) = &HILLS[n];
        make(name, *map, pieces)
    })
}

/// The side of the road nearer the camera, where the plank and the button are in plain sight.
pub fn near(way: Vec2) -> Vec2 {
    if way.y > 0.5 {
        Vec2::NEG_X
    } else {
        Vec2::NEG_Y
    }
}

/// The ball stops this far short of a deck's rails, so a marble can always get in behind it.
const ROOM: f32 = 0.62;

struct Maker {
    hill: Hill,
    at: Vec3,
    way: Vec2,
    /// The deck the open end leaves, and the ways through its fence so far.
    deck: (Road, Vec<(Side, f32, f32)>),
}

impl Maker {
    fn out(&self) -> Side {
        if self.way.y > 0.5 {
            Side::North
        } else {
            Side::East
        }
    }

    fn in_by(&self) -> Side {
        if self.way.y > 0.5 {
            Side::South
        } else {
            Side::West
        }
    }

    fn ahead(&self, on: f32, side: f32) -> Vec3 {
        self.at + (self.way * on + near(self.way) * side).extend(0.0)
    }

    /// A way through a deck's fence about the open end, its middle this far to the near side.
    fn gap(&self, side: Side, off: f32, wide: f32) -> (Side, f32, f32) {
        let middle = self.ahead(0.0, off);
        let along = match side {
            Side::North | Side::South => middle.x,
            Side::East | Side::West => middle.y,
        };
        (side, along, wide)
    }

    fn fence(&mut self) {
        let (deck, gaps) = &self.deck;
        let middle = (deck.a + deck.b) / 2.0;
        for r in fence(deck, gaps) {
            self.hill.course.rails.push(r);
            let in_by = match (r.a.x - r.b.x).abs() < 0.01 {
                true => Vec3::X * (middle.x - r.a.x).signum(),
                false => Vec3::Y * (middle.y - r.a.y).signum(),
            } * ROOM;
            let (a, b) = (r.a + in_by, r.b + in_by);
            self.hill.guards.push(Rail { a, b });
        }
    }

    /// A deck at the open end, `long` the way it is going, come in to through `gap`.
    fn deck(&mut self, long: f32, gap: (Side, f32, f32)) {
        self.fence();
        let middle = self.ahead(long / 2.0, 0.0);
        let size = match self.way.y > 0.5 {
            true => Vec2::new(REST, long),
            false => Vec2::new(long, REST),
        };
        let road = deck(middle.x, middle.y, middle.z, size.x, size.y);
        self.hill.course.roads.push(road);
        self.deck = (road, vec![gap]);
        self.at = self.ahead(long, 0.0);
    }

    fn climb(&mut self, long: f32, rise: f32, slides: bool) {
        let gap = self.gap(self.out(), 0.0, ROAD);
        self.deck.1.push(gap);
        let to = self.ahead(long, 0.0) + Vec3::Z * rise;
        let road = ramp(self.at, to, ROAD, Kind::Ramp);
        self.hill.course.roads.push(road);
        self.hill.course.rails.extend(both_sides(&road));
        self.hill.guards.extend(both_sides(&road));
        let slide = Slide {
            head: to,
            foot: self.at,
        };
        self.hill.slides.push(slides.then_some(slide));
        self.at = to;
        self.deck(REST, self.gap(self.in_by(), 0.0, ROAD));
        let middle = self.ahead(-REST / 2.0, 0.0);
        let way = self.way;
        self.hill.rests.push(Rest { middle, way });
        self.hill.ways_out.push(None);
        let checkpoint = whole(&self.deck.0);
        self.hill.course.checkpoints.push(checkpoint);
    }

    fn turn(&mut self) {
        let middle = self.ahead(-REST / 2.0, 0.0);
        self.way = Vec2::new(self.way.y, self.way.x);
        self.at = middle + (self.way * REST / 2.0).extend(0.0);
    }

    /// The two ends of a line across a gap.
    fn over(&self, side: f32) -> [Vec3; 2] {
        [self.ahead(0.0, side), self.ahead(GAP, side)]
    }

    fn bridge(&mut self) {
        // Over the board and the plank beside it.
        let far = BESIDE + PLANK / 2.0;
        let (off, wide) = ((far - BOARD_HALF) / 2.0, far + BOARD_HALF);
        let gap = self.gap(self.out(), off, wide);
        self.deck.1.push(gap);
        let hinge = self.at;
        let [a, b] = self.over(BESIDE);
        self.hill.course.roads.push(ramp(a, b, PLANK, Kind::Plank));
        let [a, b] = self.over(far - 0.05);
        self.hill.course.rails.push(Rail { a, b });
        for side in [BOARD_HALF, -BOARD_HALF] {
            let [a, b] = self.over(side);
            self.hill.guards.push(Rail { a, b });
        }
        for on in [0.0, GAP] {
            let (a, b) = (self.ahead(on, BOARD_HALF), self.ahead(on, far));
            self.hill.guards.push(Rail { a, b });
        }
        self.at = self.ahead(GAP, 0.0);
        let button = self.ahead(ACROSS * 0.6, BESIDE);
        self.deck(ACROSS, self.gap(self.in_by(), off, wide));
        let way = self.way;
        if let Some(out) = self.hill.ways_out.last_mut() {
            *out = Some(self.hill.gates.len());
        }
        self.hill.gates.push(Gate { hinge, way, button });
    }
}

fn make(name: &'static str, map: Map, pieces: &[Piece]) -> Hill {
    let start = deck(0.0, 0.0, 0.0, 8.0, 8.0);
    let mut m = Maker {
        hill: Hill {
            name,
            course: Course {
                map,
                roads: vec![start],
                steels: Vec::new(),
                rails: Vec::new(),
                pegs: Vec::new(),
                checkpoints: vec![whole(&start)],
                ring: Vec3::ZERO,
                toys: Vec::new(),
                bridges: Vec::new(),
                gears: Vec::new(),
                lines: Vec::new(),
                look: map.course().look,
            },
            rests: vec![Rest {
                middle: p(0.0, 0.8, 0.0),
                way: Vec2::Y,
            }],
            gates: Vec::new(),
            ways_out: vec![None],
            slides: Vec::new(),
            guards: Vec::new(),
        },
        at: p(0.0, 4.0, 0.0),
        way: Vec2::Y,
        deck: (start, Vec::new()),
    };
    for piece in pieces {
        match *piece {
            Climb(long, rise, slides) => m.climb(long, rise, slides),
            Turn => m.turn(),
            Bridge => m.bridge(),
        }
    }
    m.fence();
    m.hill.course.ring = m.hill.rests[m.hill.rests.len() - 1].middle;
    m.hill
}

impl Hill {
    /// Where marble `i` of `players` starts: in rows of four behind the ball.
    pub fn start(&self, i: usize, players: usize) -> Vec3 {
        let (row, place) = ((i / 4) as f32, (i % 4) as f32);
        let in_row = (players.max(1) - i / 4 * 4).min(4) as f32;
        p(
            (place - (in_row - 1.0) / 2.0) * 1.2,
            -1.5 - row * 1.1,
            MARBLE_R,
        )
    }

    /// Where a marble that fell comes back: beside where the ball rests, not on it.
    pub fn back(&self, rest: usize) -> Vec3 {
        let rest = self.rests[rest.min(self.rests.len() - 1)];
        rest.middle + (near(rest.way) * 2.3 - rest.way * 1.2).extend(0.0)
    }

    /// The last climb's end is the cradle.
    pub fn top(&self) -> usize {
        self.rests.len() - 1
    }
}
