//! A level written as a list of pieces, one to a line, and the course they make end to end. A
//! level is long and never hard: it is railed but where a piece says so, it has a checkpoint at
//! every turn, and whatever is on it can be waited out. Its file is a few hundred bytes, so
//! hundreds of them cost little to fetch (`levels`); what is big, its drawn mesh, is made a stretch
//! at a time (`course_look`).
//!
//! The way starts toward -y, down the screen, and may turn only toward -y, +x and -x: what comes
//! later is always nearer the camera, so no road ever hides the one below it.
//!
//! ```text
//! name Over the Bridges
//! world timber
//! road 6 -1          6 m long and 1 m down
//! left               a deck that turns, and a checkpoint
//! pegs 9 -1.5        posts to weave between
//! hammer 7 -1        ...
//! ```

use box3d_rust::math_functions::atan2;
use glam::{Vec2, Vec3};

use crate::course::*;
use crate::steel::{Steel, STEEL_WIDE};

/// How wide a road is, unless its piece says otherwise.
const WIDE: f32 = 3.2;
/// The crack at each end of a seesaw, which a marble does not feel.
const CLEAR: f32 = 0.05;
/// The side of a turning deck.
const DECK: f32 = 4.4;
/// How far below the first deck the last may be: the floor is at -3.
const HIGHEST: f32 = 40.0;

/// Which way the marble is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Down,
    East,
    West,
}

impl Way {
    fn vector(self) -> Vec2 {
        match self {
            Way::Down => Vec2::NEG_Y,
            Way::East => Vec2::X,
            Way::West => Vec2::NEG_X,
        }
    }

    /// The side of a deck it leaves by, and the one it comes in by.
    fn out(self) -> Side {
        match self {
            Way::Down => Side::South,
            Way::East => Side::East,
            Way::West => Side::West,
        }
    }

    fn into(self) -> Side {
        match self {
            Way::Down => Side::North,
            Way::East => Side::West,
            Way::West => Side::East,
        }
    }
}

/// A level's file, read.
pub struct Level {
    /// In capitals, which is what the lettering has.
    pub name: String,
    pub course: Course,
}

/// What is wrong with a level, and on which line of its file.
#[derive(Debug)]
pub struct Wrong(pub usize, pub String);

/// The course so far, and where its open end is.
struct Maker {
    course: Course,
    line: Vec<(f32, f32, f32)>,
    at: Vec3,
    way: Way,
    /// The deck whose way out is still to be cut in its fence, and the side it was come in by.
    open: Option<(Road, Option<(Side, f32)>)>,
    /// How wide the last road was, where no deck is open, and how it fell for each metre.
    wide: f32,
    slope: f32,
    /// Whether that road's foot is already closed but for the way out: a table's.
    shut: bool,
    toys: u32,
}

impl Maker {
    fn new(map: Map, high: f32) -> Maker {
        let start = deck(0.0, 0.0, high, 6.0, 6.0);
        Maker {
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
            line: Vec::new(),
            at: p(0.0, -3.0, high),
            way: Way::Down,
            open: Some((start, None)),
            wide: WIDE,
            slope: 0.0,
            shut: false,
            toys: 0,
        }
    }

    /// A point `on` ahead of the open end, `side` to its left, `down` below it.
    fn ahead(&self, on: f32, side: f32, down: f32) -> Vec3 {
        let f = self.way.vector();
        self.at + (f * on + f.perp() * side).extend(-down)
    }

    /// Aims a marble nobody steers at a point ahead.
    fn aim(&mut self, on: f32, side: f32, speed: f32) {
        let to = self.ahead(on, side, 0.0);
        self.line.push((to.x, to.y, speed));
    }

    /// Fences the last deck, now that what leaves it is known to be `wide`; or where one road runs
    /// into another of a different width, has rails lead in to the narrower.
    fn leave(&mut self, wide: f32) {
        let shut = std::mem::take(&mut self.shut);
        let Some((deck, came)) = self.open.take() else {
            // Coming to a narrower one they slant in; the wider one's corners are only closed.
            let back = if wide < self.wide && !shut { 0.9 } else { 0.0 };
            let up = self.slope * back;
            let half = [self.wide, wide].map(|w| w / 2.0 - 0.05);
            if (wide - std::mem::replace(&mut self.wide, wide)).abs() > 0.1 {
                for s in [-1.0, 1.0] {
                    self.course.rails.push(Rail {
                        a: self.ahead(-back, s * half[0], -up),
                        b: self.ahead(0.0, s * half[1], 0.0),
                    });
                }
            }
            return;
        };
        let cut = |side: Side, wide: f32| {
            let middle = (deck.a + deck.b) / 2.0;
            let along = match side {
                Side::North | Side::South => middle.x,
                Side::East | Side::West => middle.y,
            };
            (side, along, wide)
        };
        let mut gaps = vec![cut(self.way.out(), wide)];
        gaps.extend(came.map(|(side, wide)| cut(side, wide)));
        self.course.rails.extend(fence(&deck, &gaps));
    }

    /// A road from the open end, which moves to its far end.
    fn road(&mut self, long: f32, drop: f32, wide: f32, kind: Kind, surface: Surface) -> Road {
        self.leave(wide);
        let to = self.ahead(long, 0.0, drop);
        let road = ramp(self.at, to, wide, kind).on(surface);
        self.course.roads.push(road);
        self.at = to;
        (self.wide, self.slope) = (wide, drop / long);
        road
    }

    fn railed(&mut self, long: f32, drop: f32, surface: Surface) -> Road {
        let road = self.road(long, drop, WIDE, Kind::Ramp, surface);
        self.course.rails.extend(both_sides(&road));
        road
    }

    /// A deck at the open end, left the way the marble is going unless a turn follows. Its fence
    /// waits for what leaves it. `came` is false for one that is jumped to.
    fn deck(&mut self, long: f32, wide: f32, came: bool) -> Road {
        let from = self.wide;
        // A road's end is as wide as the way in that is cut for it.
        if self.open.is_some() {
            self.leave(WIDE);
        }
        let middle = self.ahead(long / 2.0, 0.0, 0.0);
        let size = match self.way {
            Way::Down => Vec2::new(wide, long),
            _ => Vec2::new(long, wide),
        };
        let road = deck(middle.x, middle.y, middle.z, size.x, size.y);
        self.course.roads.push(road);
        self.aim(long / 2.0, 0.0, 3.0);
        self.at = self.ahead(long, 0.0, 0.0);
        self.open = Some((road, came.then(|| (self.way.into(), from))));
        (self.wide, self.slope) = (WIDE, 0.0);
        road
    }

    fn checkpoint(&mut self, deck: &Road) {
        self.course.checkpoints.push(whole(deck));
    }

    fn turn(&mut self, way: Way) -> Result<(), String> {
        let ways = (self.way, way);
        if ways.0 == way {
            return Err("it is already going that way".into());
        }
        if matches!(ways, (Way::East, Way::West) | (Way::West, Way::East)) {
            return Err("it would turn back on itself".into());
        }
        let deck = self.deck(DECK, DECK, true);
        self.checkpoint(&deck);
        self.way = way;
        let middle = (deck.a + deck.b) / 2.0;
        self.at = middle + (way.vector() * DECK / 2.0).extend(0.0);
        Ok(())
    }

    /// Ticks a toy starts through its beat, so no two keep time.
    fn phase(&mut self) -> u32 {
        self.toys += 1;
        self.toys * 47
    }

    /// Posts on alternate sides of a road, near enough its rails that a marble only fits past on
    /// the other side.
    fn weave(&mut self, long: f32, drop: f32, post: fn(Vec3) -> Peg) {
        const APART: f32 = 2.4;
        let many = ((long - 1.6) / APART).floor().max(1.0) as u32;
        let first = (long - (many - 1) as f32 * APART) / 2.0;
        let mut side = if self.toys.is_multiple_of(2) {
            0.8
        } else {
            -0.8
        };
        for i in 0..many {
            let on = first + i as f32 * APART;
            let peg = post(self.ahead(on, side, drop * on / long));
            self.course.pegs.push(peg);
            self.aim(on, -side * 0.7, 2.6);
            side = -side;
        }
        self.toys += 1;
        self.railed(long, drop, Surface::Grip);
    }

    fn hammer(&mut self, long: f32, drop: f32) {
        let axle = self.ahead(long / 2.0, 0.0, drop / 2.0) + Vec3::Z * HAMMER_OVER;
        let phase = self.phase();
        self.course.toys.push(Toy::Hammer {
            axle,
            ticks: 190,
            phase,
            side: self.way == Way::Down,
        });
        // Along the edge: its head is a metre wide.
        self.aim(long / 2.0 - 1.8, 1.05, 3.0);
        self.aim(long / 2.0 + 1.8, 1.05, 4.0);
        self.railed(long, drop, Surface::Grip);
    }

    fn sweeper(&mut self) {
        let wide = 6.4;
        self.aim(1.0, 1.8, 3.0);
        self.aim(3.2, 2.5, 3.5);
        self.aim(5.4, 1.8, 3.5);
        let aims = self.line.len();
        let deck = self.deck(wide, wide, true);
        self.line.truncate(aims);
        let ticks = 300;
        self.course.toys.push(Toy::Sweeper {
            at: (deck.a + deck.b) / 2.0,
            arm: 1.7,
            ticks,
        });
    }

    /// The way off the side of the road away from the player, where what stands hides nobody.
    fn far_side(&self) -> f32 {
        let left = self.way.vector().perp();
        (left.x + left.y).signum()
    }

    /// A bird that pecks a little off the middle of a road.
    fn bird(&mut self, long: f32, drop: f32) {
        let far = self.far_side();
        let phase = self.phase();
        self.course.toys.push(Toy::Bird {
            at: self.ahead(long / 2.0, 0.4 * far, drop / 2.0),
            from: self.way.vector().perp() * far,
            ticks: 130,
            phase,
        });
        self.aim(long / 2.0 - 1.4, -far, 3.0);
        self.aim(long / 2.0 + 1.4, -far, 4.0);
        self.railed(long, drop, Surface::Grip);
    }

    /// A wider road with a glove on it, and its plate, which there is room to roll past.
    fn glove(&mut self, long: f32, drop: f32) {
        const GLOVE_WIDE: f32 = 4.4;
        let far = self.far_side();
        let on = long / 2.0 + 0.6;
        self.course.toys.push(Toy::Glove {
            at: self.ahead(on, far * (GLOVE_WIDE / 2.0 - 0.1), drop * on / long),
            way: self.way.vector().perp() * -far,
            plate: self.ahead(on - 1.0, 0.0, drop * (on - 1.0) / long),
        });
        self.toys += 1;
        self.aim(on - 2.4, -far * 1.4, 3.0);
        self.aim(on + 1.0, -far * 1.4, 4.0);
        let road = self.road(long, drop, GLOVE_WIDE, Kind::Ramp, Surface::Grip);
        self.course.rails.extend(both_sides(&road));
    }

    /// A deck with a crab going from side to side over it.
    fn crab(&mut self) {
        let wide = 6.4;
        self.aim(0.2, 1.0, 3.0);
        self.aim(2.2, 2.65, 3.5);
        self.aim(4.2, 1.0, 3.5);
        let aims = self.line.len();
        let deck = self.deck(DECK, wide, true);
        self.line.truncate(aims);
        let phase = self.phase();
        self.course.toys.push(Toy::Crab {
            at: (deck.a + deck.b) / 2.0,
            side: self.way.vector().perp().abs(),
            reach: 1.3,
            ticks: 280,
            phase,
        });
    }

    /// A deck with a roller going round and round on it.
    fn roller(&mut self) {
        let (long, wide) = (7.2, 6.8);
        self.aim(0.2, 1.0, 3.0);
        self.aim(2.4, 2.85, 3.5);
        self.aim(4.8, 2.85, 3.5);
        self.aim(7.0, 1.0, 3.5);
        let aims = self.line.len();
        let deck = self.deck(long, wide, true);
        self.line.truncate(aims);
        let phase = self.phase();
        self.course.toys.push(Toy::Roller {
            at: (deck.a + deck.b) / 2.0,
            way: self.way.vector(),
            ticks: 480,
            phase,
        });
    }

    /// A run-up, a jelly pad, a gap and somewhere soft to land.
    fn jelly(&mut self) {
        self.railed(5.0, 0.5, Surface::Grip);
        self.aim(0.0, 0.0, 4.6);
        self.leave(WIDE);
        let pad = ramp(self.at, self.ahead(1.6, 0.0, 0.0), WIDE, Kind::Deck);
        self.course.roads.push(pad.on(Surface::Jelly));
        self.at = self.ahead(3.4, 0.0, 0.6);
        self.deck(5.0, WIDE + 1.4, true);
        if let Some(last) = self.line.last_mut() {
            last.2 = 4.6;
        }
    }

    /// A gap to roll straight over, with a drop to help.
    fn gap(&mut self) {
        self.railed(5.0, 0.9, Surface::Grip);
        self.aim(0.0, 0.0, 5.0);
        self.at = self.ahead(1.2, 0.0, 0.7);
        self.deck(5.0, WIDE + 1.0, true);
        if let Some(last) = self.line.last_mut() {
            last.2 = 5.0;
        }
    }

    /// Steel from the open end, bent as `bend` has it.
    fn steel(&mut self, bend: impl FnOnce(Steel) -> Steel) {
        self.leave(STEEL_WIDE);
        self.aim(0.0, 0.0, 3.0);
        let steel = bend(Steel::from(self.at, self.way.vector()));
        self.at = steel.to();
        self.course.steels.push(steel);
        (self.wide, self.slope) = (STEEL_WIDE, 0.0);
        self.aim(0.0, 0.0, 3.5);
    }

    /// A platform over a gap, that waits at each end, and somewhere level to wait for it.
    fn shuttle(&mut self, far: f32) {
        if self.open.is_none() {
            let deck = self.deck(DECK, DECK, true);
            self.checkpoint(&deck);
        }
        let half = 1.3;
        self.leave(2.0 * half);
        let (a, b) = (self.ahead(half, 0.0, 0.0), self.ahead(far - half, 0.0, 0.0));
        let ticks = (far * 60.0) as u32 + 120;
        let half = Vec2::splat(half);
        self.course.toys.push(Toy::Shuttle { a, b, half, ticks });
        self.aim(-1.2, 0.0, 2.0);
        self.aim(half.x, 0.0, 2.0);
        self.at = self.ahead(far, 0.0, 0.0);
        self.deck(DECK, DECK, true);
    }

    /// A plank that rocks over a gap, and somewhere level to wait until its near end is down.
    fn seesaw(&mut self, long: f32) {
        if self.open.is_none() {
            let deck = self.deck(DECK, DECK, true);
            self.checkpoint(&deck);
        }
        let half = Vec2::new(long / 2.0, 1.3);
        self.leave(2.0 * half.y);
        self.course.toys.push(Toy::Seesaw {
            at: self.ahead(half.x + CLEAR, 0.0, -half.x * TIP),
            way: self.way.vector(),
            half,
            ticks: 360,
        });
        self.aim(-1.2, 0.0, 2.0);
        self.aim(half.x, 0.0, 2.0);
        self.at = self.ahead(long + 2.0 * CLEAR, 0.0, 0.0);
        self.deck(DECK, DECK, true);
    }

    fn bridge(&mut self, long: f32, drop: f32) {
        self.leave(BRIDGE_WIDE);
        let bridge = Bridge {
            a: self.at,
            b: self.ahead(long, 0.0, drop),
            sag: long * 0.06,
            roped: true,
        };
        self.aim(0.0, 0.0, 2.5);
        self.course.roads.extend(bridge.roads());
        self.course.bridges.push(bridge);
        self.at = bridge.b;
        // Its end climbs a little out of the sag, which the next rails need not follow.
        (self.wide, self.slope) = (BRIDGE_WIDE, 0.0);
        self.aim(0.0, 0.0, 3.0);
    }

    /// Two planks side by side with nothing between and no rails: one for each end of a cord. The
    /// slot is narrower than a marble, so only the outsides are a drop.
    fn beams(&mut self, long: f32, drop: f32) {
        const PLANK: f32 = 1.1;
        const OFF: f32 = 0.8;
        if self.open.is_none() {
            self.deck(DECK, DECK, true);
        }
        self.leave(2.0 * OFF + PLANK);
        self.aim(0.0, OFF, 2.5);
        for side in [OFF, -OFF] {
            let a = self.ahead(0.0, side, 0.0);
            let b = self.ahead(long, side, drop);
            self.course.roads.push(ramp(a, b, PLANK, Kind::Plank));
        }
        self.aim(long, OFF, 2.5);
        self.at = self.ahead(long, 0.0, drop);
        self.wide = 2.0 * OFF + PLANK;
        let deck = self.deck(DECK, DECK, true);
        self.checkpoint(&deck);
    }

    /// Decks each a little lower than the last.
    fn steps(&mut self, many: u32) {
        for _ in 0..many {
            self.railed(2.2, 0.0, Surface::Grip);
            self.aim(-1.0, 0.0, 3.0);
            self.at.z -= 0.35;
        }
        self.railed(2.2, 0.0, Surface::Grip);
    }

    /// A wide table of bumpers with a flipper at each side of its foot.
    fn table(&mut self, long: f32, drop: f32) {
        const TABLE: f32 = 7.0;
        // Room for a marble between the last of a row and the rail, with some to spare.
        const POST: f32 = 2.2;
        let rows = ((long - 3.5) / 2.4).floor().max(1.0) as u32;
        for i in 0..rows {
            let on = 1.8 + i as f32 * 2.4;
            let odd = i % 2 == 1;
            let sides: &[f32] = if odd {
                &[-1.3, 1.3]
            } else {
                &[-POST, 0.0, POST]
            };
            for side in sides {
                let peg = Peg::bumper(self.ahead(on, *side, drop * on / long));
                self.course.pegs.push(peg);
            }
            self.aim(on, if odd { 0.0 } else { 1.2 }, 3.0);
        }
        for side in [1.0f32, -1.0] {
            let on = long - 1.0;
            let phase = self.phase();
            let f = self.way.vector();
            // It points in and down the table at rest, and bats across and back up it.
            // Not the platform's own arctangent: they differ in the last bit.
            let points = f * 0.75 - f.perp() * side * 0.66;
            let rest = atan2(points.y, points.x);
            self.course.toys.push(Toy::Flipper {
                at: self.ahead(on, side * 3.1, drop * on / long),
                long: 1.6,
                rest,
                swing: -side * 1.4,
                ticks: 130,
                phase,
            });
        }
        self.aim(long, 0.0, 3.5);
        if self.open.is_none() {
            // It closes its own corners, below.
            self.wide = TABLE;
        }
        let road = self.road(long, drop, TABLE, Kind::Ramp, Surface::Grip);
        self.course.rails.extend(both_sides(&road));
        (self.wide, self.shut) = (WIDE, true);
        // Its corners are closed at the head and the foot, but for the way in and out.
        let side = Vec3::Z.cross(road.b - road.a).normalize();
        for (end, open) in [(road.a, WIDE), (road.b, WIDE)] {
            for s in [side, -side] {
                self.course.rails.push(Rail {
                    a: end + s * (TABLE / 2.0 - 0.05),
                    b: end + s * (open / 2.0 - 0.05),
                });
            }
        }
    }

    /// A deck with a narrow plank straight on, and a railed way round for everyone else.
    fn short_cut(&mut self, long: f32, drop: f32) -> Result<(), String> {
        if self.way != Way::Down {
            return Err("a short cut only goes down the screen".into());
        }
        let out = 7.0;
        let first = self.deck(DECK, DECK, true);
        self.checkpoint(&first);
        let from = self.at;
        let to = self.ahead(long, 0.0, drop);
        self.course.roads.push(ramp(from, to, 0.9, Kind::Plank));
        self.open = None;
        let mut gaps = vec![
            (Side::North, from.x, WIDE),
            (Side::South, from.x, 0.9),
            (Side::East, from.y + DECK / 2.0, WIDE),
        ];
        self.course.rails.extend(fence(&first, &gaps));
        // Round by the east.
        self.way = Way::East;
        self.at = from + p(DECK / 2.0, DECK / 2.0, 0.0);
        self.railed(out - DECK, 0.0, Surface::Grip);
        self.turn(Way::Down)?;
        self.course.checkpoints.pop();
        self.railed(long, drop, Surface::Grip);
        self.turn(Way::West)?;
        self.course.checkpoints.pop();
        self.railed(out - DECK, 0.0, Surface::Grip);
        // Both come in here.
        self.way = Way::Down;
        self.at = to;
        let last = self.deck(DECK, DECK, true);
        self.checkpoint(&last);
        self.open = None;
        gaps = vec![
            (Side::North, to.x, 0.9),
            (Side::South, to.x, WIDE),
            (Side::East, to.y - DECK / 2.0, WIDE),
        ];
        self.course.rails.extend(fence(&last, &gaps));
        (self.wide, self.slope) = (WIDE, 0.0);
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.way != Way::Down {
            self.turn(Way::Down)?;
            self.railed(3.0, 0.2, Surface::Grip);
        }
        let from = self.wide;
        let deck = self.deck(6.2, 6.4, true);
        let middle = (deck.a + deck.b) / 2.0;
        self.course.ring = middle + p(0.0, -0.9, RING_OVER);
        self.aim(-0.6, 0.0, 3.0);
        // Nothing leaves it.
        self.open = None;
        let gaps = [(Side::North, middle.x, from)];
        self.course.rails.extend(fence(&deck, &gaps));
        Ok(())
    }

    /// One line of the file: a piece's name and its numbers.
    fn piece(&mut self, name: &str, n: &[f32]) -> Result<(), String> {
        let long = |least: f32| n.first().copied().unwrap_or(6.0).max(least);
        let drop = n.get(1).copied().unwrap_or(0.5);
        match name {
            "down" => self.turn(Way::Down)?,
            "east" => self.turn(Way::East)?,
            "west" => self.turn(Way::West)?,
            "rest" => {
                let deck = self.deck(DECK, DECK, true);
                self.checkpoint(&deck);
            }
            "road" => {
                self.railed(long(1.0), drop, Surface::Grip);
            }
            "bare" => {
                self.aim(0.0, 0.0, 2.5);
                self.road(long(2.0), drop, 2.2, Kind::Ramp, Surface::Grip);
                self.aim(0.0, 0.0, 2.5);
                self.deck(DECK, DECK, true);
            }
            "glass" => {
                self.aim(0.0, 0.0, 2.0);
                self.railed(long(2.0), drop, Surface::Glass);
                self.aim(0.0, 0.0, 2.0);
            }
            "belt" => {
                let speed = n.get(2).copied().unwrap_or(2.5);
                let flow = self.way.vector() * speed;
                self.railed(long(2.0), drop, Surface::Belt(flow));
            }
            "pegs" => self.weave(long(4.0), drop, Peg::wood),
            "bumpers" => self.weave(long(4.0), drop, Peg::bumper),
            "hammer" => self.hammer(long(6.0), drop),
            "sweeper" => self.sweeper(),
            "crab" => self.crab(),
            "roller" => self.roller(),
            "bird" => self.bird(long(5.0), drop),
            "glove" => self.glove(long(6.0), drop),
            "jelly" => self.jelly(),
            "gap" => self.gap(),
            "shuttle" => self.shuttle(long(6.0)),
            "seesaw" => self.seesaw(long(6.0)),
            "bridge" => self.bridge(long(5.0), drop),
            "beams" => self.beams(long(4.0), drop),
            "steel" => self.steel(|s| s.on(long(2.0), drop)),
            "wall" => self.steel(|s| s.on(0.8, 0.0).wall(long(1.0)).on(0.8, 0.0)),
            "loop" => self.steel(|s| s.on(0.8, 0.0).round().on(0.8, 0.0)),
            // Its face is out of sight going east.
            "drop" if self.way == Way::East => return Err("a drop cannot go east".into()),
            "drop" => self.steel(|s| s.on(0.8, 0.0).stand(-long(3.6)).on(0.8, 0.0)),
            "steps" => self.steps(long(1.0) as u32),
            "table" => self.table(long(6.0), drop),
            "cut" => self.short_cut(long(5.0), drop)?,
            _ => return Err(format!("no piece is called {name:?}")),
        }
        Ok(())
    }
}

/// Builds the pieces from a start `high` up.
fn build(map: Map, high: f32, pieces: &[(usize, &str)]) -> Result<Maker, Wrong> {
    let mut maker = Maker::new(map, high);
    for &(line, text) in pieces {
        let wrong = |what: String| Wrong(line, what);
        let mut words = text.split_whitespace();
        let name = words.next().unwrap_or_default();
        let numbers: Result<Vec<f32>, _> = words.map(str::parse).collect();
        let numbers = numbers.map_err(|e| wrong(format!("{text:?}: {e}")))?;
        maker.piece(name, &numbers).map_err(wrong)?;
    }
    let last = pieces.last().map_or(0, |l| l.0);
    maker.finish().map_err(|e| Wrong(last, e))?;
    Ok(maker)
}

impl Level {
    pub fn read(text: &str) -> Result<Level, Wrong> {
        let (mut name, mut map) = (None, None);
        let mut pieces = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            if let Some(n) = line.strip_prefix("name ") {
                name = Some(n.trim().to_uppercase());
            } else if let Some(world) = line.strip_prefix("world ") {
                let found = Map::ALL.into_iter().find(|m| m.world() == world.trim());
                map = Some(found.ok_or_else(|| Wrong(i + 1, format!("no world {world:?}")))?);
            } else {
                pieces.push((i + 1, line));
            }
        }
        let name = name.ok_or_else(|| Wrong(1, "it has no name".into()))?;
        let map = map.ok_or_else(|| Wrong(1, "it has no world".into()))?;
        // It ends a little over the floor, however far down that is.
        let fall = -build(map, 0.0, &pieces)?.at.z;
        if fall > HIGHEST {
            return Err(Wrong(1, format!("it goes down {fall} m")));
        }
        let mut made = build(map, fall + 1.5, &pieces)?;
        made.check()?;
        made.course.lines = vec![Box::leak(made.line.into_boxed_slice())];
        Ok(Level {
            name,
            course: made.course,
        })
    }

    /// How far it is from the start to the finish, metres.
    pub fn long(&self) -> f32 {
        let line = self.course.lines[0];
        let far = |w: &[(f32, f32, f32)]| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        line.windows(2).map(far).sum()
    }
}

impl Maker {
    /// No road may run into or under another.
    fn check(&self) -> Result<(), Wrong> {
        let boxes: Vec<(Vec2, Vec2)> = (self.course.roads.iter())
            .map(|r| {
                let c = r.corners().map(Vec3::truncate);
                let low = c.iter().copied().reduce(Vec2::min).unwrap_or_default();
                let high = c.iter().copied().reduce(Vec2::max).unwrap_or_default();
                (low + 0.05, high - 0.05)
            })
            .collect();
        for steel in &self.course.steels {
            // Only its own ends touch a road, and the blocks a magnet stands on touch none.
            let half = steel.wide / 2.0;
            let own = steel.parts.iter().map(|s| {
                let out = (s.side * half).truncate().abs();
                (s.at.truncate() - out, s.at.truncate() + out)
            });
            let stand = steel.magnet().map(|at| at.truncate());
            let across = steel.heading.abs() * 1.45 + steel.heading.perp().abs() * 0.5;
            for a in own.chain(stand.map(|at| (at - across, at + across))) {
                for b in &boxes {
                    if a.0.cmplt(b.1).all() && b.0.cmplt(a.1).all() {
                        return Err(Wrong(1, format!("steel runs into a road at {}", a.0)));
                    }
                }
            }
        }
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[..i] {
                if a.0.cmplt(b.1).all() && b.0.cmplt(a.1).all() {
                    let at = (a.0 + a.1) / 2.0;
                    return Err(Wrong(1, format!("it runs into itself at {at}")));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "name Test\nworld timber\n";

    #[test]
    fn a_line_that_makes_no_sense_is_named() {
        let wrong = |text: &str| Level::read(&format!("{HEAD}{text}")).err().map(|w| w.0);
        assert_eq!(wrong("road 6 0.5\nraod 5"), Some(4));
        assert_eq!(wrong("road six"), Some(3));
        assert_eq!(wrong("east\nroad 5\nwest"), Some(5));
        assert_eq!(wrong("down"), Some(3));
        assert_eq!(
            wrong("road 6 0.5 # fine\n\neast\nroad 4\ndown\nroad 5"),
            None
        );
        assert!(Level::read("road 5").is_err());
        // Back along the edge of the table it has just come down.
        assert!(wrong("road 6\neast\ntable 10 1\ndown\nwest\nroad 10").is_some());
    }
}
