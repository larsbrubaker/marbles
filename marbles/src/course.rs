//! Timber Run as data, in metres, z up. The layout is the design plan's (its Blender source is
//! GreatFriendsGames/Docs/marbles/source/first-course.py), adjusted so that roads meet edge to
//! edge: a marble crosses the joints without a step.
//!
//! The rope bridge is one smooth sagging road here; its planks are only drawn. It does not sway.

use glam::Vec3;

/// The marble's radius.
pub const MARBLE_R: f32 = 0.36;
/// How thick a road is.
pub const ROAD_THICK: f32 = 0.3;
/// How high a rail stands over its road.
pub const RAIL_HIGH: f32 = 0.5;

/// A flat or sloping road; `a` and `b` are on its top surface, on its centre line.
#[derive(Clone, Copy, Debug)]
pub struct Road {
    pub a: Vec3,
    pub b: Vec3,
    pub width: f32,
    pub kind: Kind,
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
    /// The corners of its top, counter-clockwise from above.
    pub fn corners(&self) -> [Vec3; 4] {
        let side = Vec3::Z.cross(self.b - self.a).normalize() * (self.width / 2.0);
        [self.a - side, self.b - side, self.b + side, self.a + side]
    }
}

/// A rail along the line from `a` to `b`, both on the road's surface.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    pub a: Vec3,
    pub b: Vec3,
}

/// Where a fallen marble comes back, and the box that counts as having reached it.
#[derive(Clone, Copy, Debug)]
pub struct Checkpoint {
    pub at: Vec3,
    pub half: [f32; 2],
}

pub const PEG_R: f32 = 0.3;
pub const PEG_HIGH: f32 = 0.6;

/// The hammer: its axle, how far below it the head hangs, and its swing.
pub const HAMMER_AXLE: Vec3 = Vec3::new(11.0, 14.0, 8.3);
pub const HAMMER_ARM: f32 = 2.35;
pub const HAMMER_R: f32 = 0.5;
/// Half the head's length, along the swing, without its round ends.
pub const HAMMER_HALF: f32 = 0.35;
/// Radians either side of straight down.
pub const HAMMER_SWING: f32 = 1.05;
/// Ticks for a whole swing, there and back.
pub const HAMMER_TICKS: u32 = 156;

/// The finish ring: centre and radius; it faces along y and is passed toward -y.
pub const RING: Vec3 = Vec3::new(-6.2, 0.6, 3.35);
pub const RING_R: f32 = 1.35;

const fn p(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A level deck centred on `(x, y)`, `sx` by `sy`.
fn deck(x: f32, y: f32, z: f32, sx: f32, sy: f32) -> Road {
    Road {
        a: p(x - sx / 2.0, y, z),
        b: p(x + sx / 2.0, y, z),
        width: sy,
        kind: Kind::Deck,
    }
}

fn ramp(a: Vec3, b: Vec3, width: f32, kind: Kind) -> Road {
    Road { a, b, width, kind }
}

pub const BRIDGE_X: f32 = -6.2;
pub const BRIDGE_Y: (f32, f32) = (11.8, 4.6);
pub const BRIDGE_WIDE: f32 = 2.0;
const BRIDGE_PIECES: u32 = 15;

/// The bridge's surface `t` of the way across (0 to 1): a rope's sag and a gentle fall. The sag
/// is a parabola, not a sine, so every machine computes the same heights.
pub fn bridge(t: f32) -> Vec3 {
    let (y0, y1) = BRIDGE_Y;
    p(
        BRIDGE_X,
        y0 + (y1 - y0) * t,
        2.3 - 2.0 * t * (1.0 - t) - 0.3 * t,
    )
}

pub fn roads() -> Vec<Road> {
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
    roads
}

pub fn rails() -> Vec<Rail> {
    let mut out = Vec::new();
    let mut line = |points: &[Vec3]| {
        out.extend(points.windows(2).map(|w| Rail { a: w[0], b: w[1] }));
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
    out
}

/// The foot of each peg, on the peg ramp's surface. A marble fits between any two and between
/// each and the rail, so none can hold it.
pub fn pegs() -> Vec<Vec3> {
    [
        (6.6, 13.2),
        (6.6, 14.8),
        (5.0, 14.0),
        (3.4, 13.2),
        (3.4, 14.8),
    ]
    .iter()
    .map(|&(x, y)| p(x, y, 3.0 + (x - 1.0) * 2.0 / 7.0))
    .collect()
}

/// In the order they are reached; the first is where a run starts.
pub fn checkpoints() -> Vec<Checkpoint> {
    vec![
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
    ]
}

/// Where marble `i` of `players` starts: alone in the middle, or in rows of four.
pub fn start(i: usize, players: usize) -> Vec3 {
    let middle = checkpoints()[0].at + Vec3::Z * MARBLE_R;
    if players <= 1 {
        return middle;
    }
    let (row, place) = ((i / 4) as f32, (i % 4) as f32);
    let in_row = (players - i / 4 * 4).min(4) as f32;
    middle + p(0.9 - row * 1.1, (place - (in_row - 1.0) / 2.0) * 1.2, 0.0)
}

/// The height below which a marble has fallen off, everywhere on the course.
pub fn fallen(at: Vec3) -> bool {
    // The course drops as it goes, so "off" is measured from the lowest road near the marble:
    // the two halves of the course are 14 m apart along y or 10 m along x.
    let floor = if at.x > 8.0 {
        5.0
    } else if at.x > 2.0 && at.y < 7.0 {
        6.0
    } else if at.x > -3.2 {
        if at.y < 7.0 {
            8.0
        } else {
            3.0
        }
    } else if at.y < 9.0 && at.y > -3.0 {
        1.5
    } else {
        2.3
    };
    at.z < floor - 2.5
}
