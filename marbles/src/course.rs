//! What a course is made of, as data, in metres, z up: roads that meet edge to edge, so a marble
//! crosses the joints without a step, rails, pegs, moving toys, and one rule of the world it is
//! in, which its roads' surfaces carry. `courses` holds each one; `roads`, `toys` and `sim` put
//! one in the physics, and `course_look` draws it.

use std::sync::OnceLock;

use glam::{Vec2, Vec3};

use crate::courses;
use crate::steel::{self, Held, Steel};

/// The marble's radius.
pub const MARBLE_R: f32 = 0.36;
/// How thick a road is.
pub const ROAD_THICK: f32 = 0.3;
/// How high a rail stands over its road.
pub const RAIL_HIGH: f32 = 0.5;
pub const PEG_R: f32 = 0.3;
pub const PEG_HIGH: f32 = 0.6;
/// The finish ring's radius, and how high its middle is over the deck.
pub const RING_R: f32 = 1.35;
pub const RING_OVER: f32 = 1.35;
pub const BRIDGE_WIDE: f32 = 2.0;

/// Which course.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Map {
    #[default]
    Timber,
    Tin,
    Flipper,
    Glass,
    Jelly,
    Magnet,
}

impl Map {
    pub const ALL: [Map; 6] = [
        Map::Timber,
        Map::Tin,
        Map::Flipper,
        Map::Glass,
        Map::Jelly,
        Map::Magnet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Map::Timber => "TIMBER RUN",
            Map::Tin => "TIN WORKS",
            Map::Flipper => "FLIPPER ALLEY",
            Map::Glass => "GLASSHOUSE",
            Map::Jelly => "JELLY PIER",
            Map::Magnet => "MAGNET LOOP",
        }
    }

    /// What a level's file calls its world.
    pub fn world(self) -> &'static str {
        match self {
            Map::Timber => "timber",
            Map::Tin => "tin",
            Map::Flipper => "flipper",
            Map::Glass => "glass",
            Map::Jelly => "jelly",
            Map::Magnet => "magnet",
        }
    }

    /// What its world is called over the levels in it.
    pub fn world_name(self) -> &'static str {
        match self {
            Map::Timber => "TIMBER",
            Map::Tin => "TIN",
            Map::Flipper => "FLIPPERS",
            Map::Glass => "GLASS",
            Map::Jelly => "JELLY",
            Map::Magnet => "MAGNETS",
        }
    }

    /// The rule of its world.
    pub fn rule(self) -> &'static str {
        match self {
            Map::Timber => "Wood grips. The place to learn",
            Map::Tin => "The floor moves. Learn the beat",
            Map::Flipper => "Everything bounces you",
            Map::Glass => "Glass slides. Brake early",
            Map::Jelly => "Jelly throws you. Aim first",
            Map::Magnet => "Steel holds you. Just keep going",
        }
    }

    /// The colour its name goes by: its room's.
    pub fn course_tint(self) -> u32 {
        self.course().look.back
    }

    pub fn course(self) -> &'static Course {
        static ALL: [OnceLock<Course>; Map::ALL.len()] =
            [const { OnceLock::new() }; Map::ALL.len()];
        ALL[self as usize].get_or_init(|| match self {
            Map::Timber => courses::timber::course(),
            Map::Tin => courses::tin::course(),
            Map::Flipper => courses::flipper::course(),
            Map::Glass => courses::glass::course(),
            Map::Jelly => courses::jelly::course(),
            Map::Magnet => courses::magnet::course(),
        })
    }
}

/// A way round for a marble nobody steers: x, y and the speed to pass each point at.
pub type Line = &'static [(f32, f32, f32)];

pub struct Course {
    pub map: Map,
    pub roads: Vec<Road>,
    /// Track that holds a marble whichever way it faces (`steel`).
    pub steels: Vec<Steel>,
    pub rails: Vec<Rail>,
    pub pegs: Vec<Peg>,
    /// In the order they are reached; the first is where a run starts.
    pub checkpoints: Vec<Checkpoint>,
    /// The middle of the finish ring; it faces along y and is passed toward -y.
    pub ring: Vec3,
    pub toys: Vec<Toy>,
    pub bridges: Vec<Bridge>,
    /// Where big gears turn, for show.
    pub gears: Vec<Vec3>,
    /// The safe way, then the bold one.
    pub lines: Vec<Line>,
    pub look: Look,
}

/// A rope bridge: one smooth sagging road, whose planks are only drawn. It does not sway.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    pub a: Vec3,
    pub b: Vec3,
    pub sag: f32,
    /// Its ropes hold a marble in; they are drawn either way.
    pub roped: bool,
}

impl Bridge {
    /// Its surface `t` of the way across (0 to 1). The sag is a parabola, so every machine
    /// computes the same heights.
    pub fn at(&self, t: f32) -> Vec3 {
        self.a + (self.b - self.a) * t - Vec3::Z * (4.0 * self.sag * t * (1.0 - t))
    }

    pub fn roads(&self) -> impl Iterator<Item = Road> + '_ {
        const PIECES: u32 = 15;
        let at = |i: u32| self.at(i as f32 / PIECES as f32);
        (0..PIECES).map(move |i| ramp(at(i), at(i + 1), BRIDGE_WIDE, Kind::Bridge))
    }

    /// What its ropes stop a marble with, if they do.
    pub fn ropes(&self) -> impl Iterator<Item = Rail> + '_ {
        let roads = self.roads().filter(|_| self.roped);
        roads.flat_map(|r| both_sides(&r))
    }
}

/// The colours of its world.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub top: Top,
    pub blocks: [u32; 3],
    /// The room it stands in.
    pub back: u32,
}

/// What its roads are topped with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Top {
    Maple,
    Tin,
    Enamel,
}

/// What a road does to a marble on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Surface {
    #[default]
    Grip,
    /// It moves this fast, m/s.
    Belt(Vec2),
    Glass,
    /// It throws up whatever touches it.
    Jelly,
}

/// A flat or sloping road; `a` and `b` are on its top surface, on its centre line.
#[derive(Clone, Copy, Debug)]
pub struct Road {
    pub a: Vec3,
    pub b: Vec3,
    pub width: f32,
    pub kind: Kind,
    pub surface: Surface,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A level place to stand.
    Deck,
    Ramp,
    /// The narrow short cut.
    Plank,
    /// A piece of the bridge.
    Bridge,
}

impl Road {
    pub fn on(self, surface: Surface) -> Road {
        Road { surface, ..self }
    }

    /// The corners of its top, counter-clockwise from above.
    pub fn corners(&self) -> [Vec3; 4] {
        let side = Vec3::Z.cross(self.b - self.a).normalize() * (self.width / 2.0);
        [self.a - side, self.b - side, self.b + side, self.a + side]
    }

    /// The nearest point of its top to one over or beside it, seen from above.
    pub fn nearest(&self, at: Vec2) -> Vec3 {
        let along = (self.b - self.a).truncate();
        let long = along.length();
        let way = along / long;
        let off = at - self.a.truncate();
        let run = off.dot(way).clamp(0.0, long);
        let half = self.width / 2.0;
        let side = off.dot(way.perp()).clamp(-half, half);
        let flat = self.a.truncate() + way * run + way.perp() * side;
        flat.extend(self.a.z + (self.b.z - self.a.z) * run / long)
    }
}

/// A rail along the line from `a` to `b`, both on the road's surface.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    pub a: Vec3,
    pub b: Vec3,
}

/// A post to weave round; one that kicks throws back whatever hits it, this fast.
#[derive(Clone, Copy, Debug)]
pub struct Peg {
    pub at: Vec3,
    pub kick: f32,
}

impl Peg {
    pub fn wood(at: Vec3) -> Peg {
        Peg { at, kick: 0.0 }
    }

    pub fn bumper(at: Vec3) -> Peg {
        Peg { at, kick: 4.5 }
    }
}

/// Where a fallen marble comes back, and the box that counts as having reached it.
#[derive(Clone, Copy, Debug)]
pub struct Checkpoint {
    pub at: Vec3,
    pub half: [f32; 2],
}

/// Something that moves on a fixed beat, the same for everyone and every replay. Times are ticks;
/// `phase` is how far through its beat it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Toy {
    /// Swings along x, or along y with `side`.
    Hammer {
        axle: Vec3,
        ticks: u32,
        phase: u32,
        side: bool,
    },
    /// A bar turning flat over the floor at `at`, `arm` long to each side.
    Sweeper { at: Vec3, arm: f32, ticks: u32 },
    /// A paddle on the floor that bats round from `rest` by `swing`, radians.
    Flipper {
        at: Vec3,
        long: f32,
        rest: f32,
        swing: f32,
        ticks: u32,
        phase: u32,
    },
    /// A platform that waits at `a`, goes to `b`, waits, and comes back.
    Shuttle {
        a: Vec3,
        b: Vec3,
        half: Vec2,
        ticks: u32,
    },
    /// A plank over a gap, `half` as long along `way` and as broad, that rocks about the middle of
    /// its top, `at`: the near end is down for a while, then the far one. An end that is down is
    /// level with the road there.
    Seesaw {
        at: Vec3,
        way: Vec2,
        half: Vec2,
        ticks: u32,
    },
    /// A crab that scuttles `reach` to each end of `side`, a unit vector, and nips there.
    Crab {
        at: Vec3,
        side: Vec2,
        reach: f32,
        ticks: u32,
        phase: u32,
    },
    /// A bird beside the road that pecks at `at`, standing off `from` there.
    Bird {
        at: Vec3,
        from: Vec2,
        ticks: u32,
        phase: u32,
    },
    /// A boxing glove in a box with its back at `at`, that punches along `way` a moment after
    /// someone rolls over its `plate`.
    Glove { at: Vec3, way: Vec2, plate: Vec3 },
    /// A steamroller going round `at`, longest along `way`.
    Roller {
        at: Vec3,
        way: Vec2,
        ticks: u32,
        phase: u32,
    },
}

/// How far a seesaw tips each way, as the sine of that angle.
pub const TIP: f32 = 0.1;

/// A hammer: how far below its axle the head hangs, and its size.
pub const HAMMER_ARM: f32 = 2.35;
pub const HAMMER_R: f32 = 0.5;
/// Half the head's length, along the swing, without its round ends.
pub const HAMMER_HALF: f32 = 0.35;
/// Radians either side of straight down.
pub const HAMMER_SWING: f32 = 1.05;
/// How high a hammer's axle is over the road it sweeps.
pub const HAMMER_OVER: f32 = 3.3;

pub const fn p(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A level deck centred on `(x, y)`, `sx` by `sy`.
pub fn deck(x: f32, y: f32, z: f32, sx: f32, sy: f32) -> Road {
    ramp(p(x - sx / 2.0, y, z), p(x + sx / 2.0, y, z), sy, Kind::Deck)
}

pub fn ramp(a: Vec3, b: Vec3, width: f32, kind: Kind) -> Road {
    Road {
        a,
        b,
        width,
        kind,
        surface: Surface::Grip,
    }
}

/// How far in from a road's edge a rail stands.
const INSET: f32 = 0.05;

/// Rails along both sides of a road.
pub fn both_sides(road: &Road) -> [Rail; 2] {
    let side = Vec3::Z.cross(road.b - road.a).normalize() * (road.width / 2.0 - INSET);
    [side, -side].map(|s| Rail {
        a: road.a + s,
        b: road.b + s,
    })
}

/// A side of a deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    North,
    East,
    South,
    West,
}

/// Rails round a deck, but for gaps: each a side, where on it the middle is (x or y), and how wide.
pub fn fence(deck: &Road, gaps: &[(Side, f32, f32)]) -> Vec<Rail> {
    let half = Vec2::new((deck.b.x - deck.a.x) / 2.0, deck.width / 2.0) - INSET;
    let middle = ((deck.a + deck.b) / 2.0).truncate();
    let z = deck.a.z;
    let mut out = Vec::new();
    for side in [Side::North, Side::East, Side::South, Side::West] {
        let flat = matches!(side, Side::North | Side::South);
        let (from, to) = match flat {
            true => (middle.x - half.x, middle.x + half.x),
            false => (middle.y - half.y, middle.y + half.y),
        };
        let at = |t: f32| match side {
            Side::North => p(t, middle.y + half.y, z),
            Side::South => p(t, middle.y - half.y, z),
            Side::East => p(middle.x + half.x, t, z),
            Side::West => p(middle.x - half.x, t, z),
        };
        let mut open: Vec<(f32, f32)> = (gaps.iter().filter(|g| g.0 == side))
            .map(|g| (g.1 - g.2 / 2.0, g.1 + g.2 / 2.0))
            .collect();
        open.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut start = from;
        for (low, high) in open.into_iter().chain([(to, to)]) {
            if low - start > 0.15 {
                out.push(Rail {
                    a: at(start),
                    b: at(low.min(to)),
                });
            }
            start = start.max(high);
        }
    }
    out
}

/// A checkpoint that is all of a deck.
pub fn whole(deck: &Road) -> Checkpoint {
    Checkpoint {
        at: (deck.a + deck.b) / 2.0,
        half: [(deck.b.x - deck.a.x) / 2.0, deck.width / 2.0],
    }
}

impl Course {
    /// Where marble `i` of `players` starts: alone in the middle, or in rows of four.
    pub fn start(&self, i: usize, players: usize) -> Vec3 {
        let middle = self.checkpoints[0].at + Vec3::Z * MARBLE_R;
        if players <= 1 {
            return middle;
        }
        let (row, place) = ((i / 4) as f32, (i % 4) as f32);
        let in_row = (players - i / 4 * 4).min(4) as f32;
        middle + p(0.9 - row * 1.1, (place - (in_row - 1.0) / 2.0) * 1.2, 0.0)
    }

    /// The steel that holds a marble at `at`, if any does.
    pub fn held(&self, at: Vec3) -> Option<Held> {
        steel::held(&self.steels, at)
    }

    /// Whether a marble here has fallen off: well below every road it is near.
    pub fn fallen(&self, at: Vec3) -> bool {
        if self.held(at).is_some() {
            return false;
        }
        const NEAR: f32 = 4.5;
        let flat = at.truncate();
        let (mut near, mut low) = ((f32::MAX, 0.0), f32::MAX);
        let steel = self.steels.iter().flat_map(|s| &s.parts).map(|p| p.at);
        for top in self.roads.iter().map(|r| r.nearest(flat)).chain(steel) {
            let far = top.truncate().distance(flat);
            if far < near.0 {
                near = (far, top.z);
            }
            if far < NEAR {
                low = low.min(top.z);
            }
        }
        at.z < low.min(near.1) - 2.5
    }

    /// The road a marble whose middle is `at` stands on.
    pub fn under(&self, at: Vec3) -> Option<&Road> {
        self.roads.iter().find(|road| {
            let top = road.nearest(at.truncate());
            top.truncate().distance(at.truncate()) < 0.01 && (at.z - MARBLE_R - top.z).abs() < 0.12
        })
    }
}
