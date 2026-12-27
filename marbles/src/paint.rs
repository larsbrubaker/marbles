//! Wet Paint: every marble leaves its colour on the floor, and whoever has the most of it at the
//! bell wins. Your own paint is fast and everyone else's is sticky, and a burst splashes wide. The
//! floor is a pitch's (`pitch`), kept here as small squares that each know whose they are.

use glam::Vec2;

use crate::pitch::{self, Contest, HALF};
use crate::sim::{Sim, HZ};

/// How many squares along and across, and one's side.
pub const ALONG: usize = 44;
pub const ACROSS: usize = 25;
pub const SIDE: f32 = 2.0 * HALF.x / ALONG as f32;
/// How far round a marble the floor is painted, rolling, and just after a burst.
const TRAIL: f32 = 0.36;
const SPLASH: f32 = 0.95;
const SPLASHING: u32 = HZ / 4;
/// The share of its push a marble has on its own paint and on someone else's.
const FAST: f32 = 1.22;
const STICKY: f32 = 0.6;

/// Whose each square is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Paint {
    /// 0 for nobody's, or one more than the player's number.
    cells: Vec<u8>,
    /// Whether it counts yet.
    pub live: bool,
}

/// The middle of square `i`, on the pitch.
pub fn middle(i: usize) -> Vec2 {
    let (x, y) = (i % ALONG, i / ALONG);
    Vec2::new(
        (x as f32 + 0.5 - ALONG as f32 / 2.0) * SIDE,
        (y as f32 + 0.5 - ACROSS as f32 / 2.0) * SIDE,
    )
}

/// The squares whose middles are within `r` of a point of the pitch.
fn round(at: Vec2, r: f32) -> impl Iterator<Item = usize> {
    let cell = |v: f32, many: usize| (v / SIDE + many as f32 / 2.0).floor() as i32;
    let far = (r / SIDE).ceil() as i32 + 1;
    let (x, y) = (cell(at.x, ALONG), cell(at.y, ACROSS));
    (y - far..=y + far).flat_map(move |y| {
        (x - far..=x + far).filter_map(move |x| {
            let on = (0..ALONG as i32).contains(&x) && (0..ACROSS as i32).contains(&y);
            let i = on.then(|| y as usize * ALONG + x as usize)?;
            (middle(i).distance_squared(at) < r * r).then_some(i)
        })
    })
}

/// Whether a marble can get to a square: the corners are cut off.
pub fn counts(i: usize) -> bool {
    let p = middle(i).abs();
    p.x + p.y < HALF.x + HALF.y - pitch::CORNER
}

impl Paint {
    pub fn new() -> Paint {
        Paint {
            cells: vec![0; ALONG * ACROSS],
            live: false,
        }
    }
}

impl Sim {
    /// `players` marbles on a floor to paint. Nothing is painted until `go`.
    pub fn painting(players: usize) -> Sim {
        let mut sim = Sim::pitch(Contest::Paint, players);
        sim.paint = Some(Paint::new());
        sim
    }

    /// Whose paint is on a square.
    pub fn painted(&self, i: usize) -> Option<usize> {
        let cell = *self.paint.as_ref()?.cells.get(i)?;
        usize::from(cell).checked_sub(1)
    }

    /// Whose paint is under a point of the pitch.
    pub fn paint_at(&self, at: Vec2) -> Option<usize> {
        let cell = |v: f32, many: usize| {
            let i = (v / SIDE + many as f32 / 2.0).floor();
            (i >= 0.0 && i < many as f32).then_some(i as usize)
        };
        self.painted(cell(at.y, ACROSS)? * ALONG + cell(at.x, ALONG)?)
    }

    /// How many squares each player has, and how many there are.
    pub fn covered(&self) -> (Vec<u32>, u32) {
        let mut each = vec![0; self.players()];
        let mut all = 0;
        for i in (0..ALONG * ACROSS).filter(|i| counts(*i)) {
            all += 1;
            if let Some(who) = self.painted(i) {
                each[who] += 1;
            }
        }
        (each, all)
    }

    /// The share of its push a marble has for the paint it is rolling into: what is under it is
    /// its own already.
    pub(crate) fn wet(&self, who: usize) -> f32 {
        if self.paint.is_none() {
            return 1.0;
        }
        let v = self.velocity(who).truncate();
        let ahead = v.normalize_or_zero() * (TRAIL + SIDE);
        let at = pitch::local(self.marble(who).at.truncate() + ahead);
        match self.paint_at(at) {
            None => 1.0,
            Some(by) if by == who => FAST,
            Some(_) => STICKY,
        }
    }

    /// The paint's part of a tick.
    pub(crate) fn spread(&mut self) {
        if !self.paint.as_ref().is_some_and(|p| p.live) {
            return;
        }
        // Turn about, so where two meet neither always has the last of it.
        let many = self.players();
        for k in 0..many {
            let who = (k + self.tick as usize) % many;
            let at = pitch::local(self.marble(who).at.truncate());
            let burst = self.state(who).burst;
            let splash = burst.is_some_and(|b| self.tick - b < SPLASHING);
            let r = if splash { SPLASH } else { TRAIL };
            if let Some(paint) = &mut self.paint {
                for i in round(at, r) {
                    paint.cells[i] = who as u8 + 1;
                }
            }
        }
    }

    pub(crate) fn hash_paint(&self, mut hash: u64) -> u64 {
        if let Some(paint) = &self.paint {
            for c in paint.cells.iter().chain([&u8::from(paint.live)]) {
                hash = (hash ^ u64::from(*c)).wrapping_mul(0x0100_0000_01B3);
            }
        }
        hash
    }
}
