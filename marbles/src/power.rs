//! What a marble is made of, for a while. In a round of Knockout a token comes up on the floor now
//! and then, and whoever rolls over it is steel, rubber, ghost or magnet for eight seconds. Where
//! and which comes from the round's number alone, so every machine has the same.

use box3d_rust::shape::{shape_get_filter, shape_set_filter};
use glam::Vec2;

use crate::arena::{self, Tile};
use crate::course::MARBLE_R;
use crate::physics::{COURSE, MARBLE};
use crate::sim::{Event, Sim, HZ};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Heavy: it shoves harder, is hardly shoved, and is slow to turn.
    Steel,
    /// It bursts into a hop, over a hole if there is one.
    Rubber,
    /// Marbles pass through it.
    Ghost,
    /// It drags the marbles near it along.
    Magnet,
}

/// Ticks one lasts.
pub const LASTS: u32 = HZ * 8;
/// Ticks from GO to the first token, and from one going to the next.
const FIRST: u32 = HZ * 4;
const NEXT: u32 = HZ * 4;
/// A token only comes up on a tile with this long left, in ticks.
const STAYS: i32 = 60 * 7;
/// How near a marble's middle must come to take one.
const REACH: f32 = MARBLE_R + 0.32;
/// How far a magnet reaches, and how hard it pulls right beside it, m/s².
pub const PULL_REACH: f32 = 3.0;
const PULL: f32 = 7.5;
/// How fast rubber leaves the floor when it bursts, m/s.
pub(crate) const HOP: f32 = 4.2;

impl Power {
    pub const ALL: [Power; 4] = [Power::Steel, Power::Rubber, Power::Ghost, Power::Magnet];

    pub fn name(self) -> &'static str {
        match self {
            Power::Steel => "STEEL!",
            Power::Rubber => "RUBBER!",
            Power::Ghost => "GHOST!",
            Power::Magnet => "MAGNET!",
        }
    }

    /// What it is good for, to someone who has just become it.
    pub fn how(self) -> &'static str {
        match self {
            Power::Steel => "You are heavy. Shove them off",
            Power::Rubber => "Burst to hop, even over a hole",
            Power::Ghost => "Nobody can touch you",
            Power::Magnet => "Drag them to the edge",
        }
    }

    /// The share of its steering it keeps.
    pub(crate) fn push(self) -> f32 {
        if self == Power::Steel {
            0.7
        } else {
            1.0
        }
    }
}

/// The share of a shove that `from` gives and `to` takes.
pub(crate) fn shove(from: Option<Power>, to: Option<Power>) -> f32 {
    let given = if from == Some(Power::Steel) { 1.7 } else { 1.0 };
    let taken = if to == Some(Power::Steel) { 0.3 } else { 1.0 };
    given * taken
}

/// A token on the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    pub tile: Tile,
    pub power: Power,
    /// The tick it came up.
    pub since: u32,
}

/// The tokens of a round: the one there now, if one is, and when the next is due.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tokens {
    pub now: Option<Token>,
    due: Option<u32>,
    /// How many there have been.
    count: u32,
}

impl Tokens {
    /// No more this round.
    pub fn close(&mut self) {
        self.now = None;
        self.due = Some(u32::MAX);
    }
}

/// A number drawn for the `count`th token of a round.
fn lot(round: u32, count: u32) -> u32 {
    let mut x = round.wrapping_mul(0x9E37_79B9) ^ count.wrapping_mul(0x85EB_CA6B) ^ 0x5BD1;
    for _ in 0..3 {
        x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    }
    x ^ (x >> 13)
}

impl Sim {
    /// What a marble is made of just now, unless it is glass.
    pub fn power(&self, who: usize) -> Option<Power> {
        let state = self.state(who);
        let (power, until) = state.power?;
        // A ghost stays one until it is clear of everyone, or it would burst out of them.
        (until > self.tick || self.is_ghost_inside(who, power)).then_some(power)
    }

    /// Ticks it has left.
    pub fn power_left(&self, who: usize) -> u32 {
        let until = self.state(who).power.map_or(0, |(_, until)| until);
        until.saturating_sub(self.tick)
    }

    pub fn token(&self) -> Option<Token> {
        self.floor.as_ref()?.tokens.now
    }

    fn is_ghost_inside(&self, who: usize, power: Power) -> bool {
        let at = self.marble(who).at;
        let inside = |o: usize| self.marble(o).at.distance(at) < 2.0 * MARBLE_R + 0.02;
        power == Power::Ghost && (0..self.players()).any(|o| o != who && inside(o))
    }

    /// Makes `who` this from now on, for its while.
    pub fn become_power(&mut self, who: usize, power: Power) {
        self.set_glass(who);
        self.marbles[who].state.power = Some((power, self.tick + LASTS));
        if power == Power::Ghost {
            self.touch_marbles(who, false);
        }
        self.events.push((who, Event::Took(power)));
    }

    fn set_glass(&mut self, who: usize) {
        if let Some((Power::Ghost, _)) = self.marbles[who].state.power.take() {
            self.touch_marbles(who, true);
        }
    }

    fn touch_marbles(&mut self, who: usize, touches: bool) {
        let shape = self.marbles[who].shape;
        let mut filter = shape_get_filter(&self.world, shape);
        filter.mask_bits = if touches { COURSE | MARBLE } else { COURSE };
        shape_set_filter(&mut self.world, shape, filter, true);
    }

    /// The tokens' and powers' part of a tick.
    pub(crate) fn empower(&mut self) {
        for who in 0..self.players() {
            if self.state(who).power.is_some() && self.power(who).is_none() {
                self.set_glass(who);
            }
            if self.power(who) == Some(Power::Magnet) {
                self.pull(who);
            }
        }
        let tick = self.tick;
        let Some(due) = self.floor.as_ref().and_then(|f| {
            let live = f.live().filter(|_| f.is_round())?;
            Some(f.tokens.due.unwrap_or(live + FIRST))
        }) else {
            return;
        };
        let Some(token) = self.token() else {
            if tick >= due {
                self.put_token();
            }
            return;
        };
        let at = token.tile.middle();
        let taker = (0..self.players()).find(|i| {
            let m = self.marble(*i).at;
            let there = m.truncate().distance(at) < REACH && (m.z - arena::TOP) < 1.0;
            there && !self.state(*i).falling() && !self.state(*i).out
        });
        let gone = self.tile_left(token.tile) <= 0;
        if let Some(who) = taker {
            self.become_power(who, token.power);
        }
        if taker.is_some() || gone {
            if let Some(floor) = &mut self.floor {
                floor.tokens.now = None;
                floor.tokens.due = Some(tick + NEXT);
            }
        }
    }

    fn put_token(&mut self) {
        let Some(floor) = &self.floor else { return };
        let lot = lot(floor.round().unwrap_or(0), floor.tokens.count);
        let clear = |t: &Tile| {
            let posts = arena::posts().any(|p| p == *t);
            let near = |i| self.marble(i).at.truncate().distance(t.middle()) < 1.2;
            !posts && self.tile_left(*t) > STAYS && !(0..self.players()).any(near)
        };
        let free: Vec<Tile> = arena::tiles().filter(clear).collect();
        // Near the end no tile stays long enough, and the round needs no more help.
        let Some(tile) = free.get(lot as usize % free.len().max(1)).copied() else {
            return;
        };
        let power = Power::ALL[(lot >> 16) as usize % Power::ALL.len()];
        let since = self.tick;
        if let Some(floor) = &mut self.floor {
            floor.tokens.count += 1;
            floor.tokens.now = Some(Token { tile, power, since });
        }
    }

    /// A magnet's tick. Whoever it drags over the edge is its doing.
    fn pull(&mut self, who: usize) {
        let at = self.marble(who).at.truncate();
        for other in (0..self.players()).filter(|o| *o != who) {
            let off = at - self.marble(other).at.truncate();
            let far = off.length();
            let out = self.state(other).falling() || self.state(other).out;
            // Steel is what a magnet is for; a ghost is not there at all.
            let hold = match self.power(other) {
                Some(Power::Ghost) => 0.0,
                Some(Power::Steel) => 1.4,
                _ => 1.0,
            };
            if out || hold == 0.0 || !(0.05..PULL_REACH).contains(&far) {
                continue;
            }
            let near: Vec2 = off / far * PULL * hold * (1.0 - 0.6 * far / PULL_REACH);
            self.force(other, near);
            // Whoever has just hit it there keeps the credit.
            if !self.is_blamed(other) {
                self.blame(other, who);
            }
        }
    }

    /// `hash` with how everyone is, what they are made of, and the token there is.
    pub(crate) fn hash_powers(&self, mut hash: u64) -> u64 {
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        for (who, marble) in self.marbles.iter().enumerate() {
            let s = &marble.state;
            let (by, touched) = s.touched.map_or((0, 0), |(by, at)| (by as u32 + 1, at));
            let when = |t: Option<u32>| t.map_or(0, |t| t + 1);
            [
                by,
                touched,
                when(s.burst),
                when(s.fell_at),
                when(s.finished),
            ]
            .into_iter()
            .chain([s.wind, u32::from(s.out), s.checkpoint as u32])
            .chain([when(s.started), s.falls, u32::from(s.grounded)])
            .for_each(&mut add);
            if let Some((power, until)) = s.power {
                [who as u32, power as u32, until]
                    .into_iter()
                    .for_each(&mut add);
            }
        }
        if let Some(floor) = &self.floor {
            let when = |t: Option<u32>| t.map_or(0, |t| t + 1);
            let begun = [when(floor.live()), when(floor.round())];
            [floor.tokens.due.unwrap_or(0), floor.tokens.count]
                .into_iter()
                .chain(begun)
                .for_each(&mut add);
        }
        if let Some(t) = self.token() {
            [t.tile.cell() as u32, t.power as u32, t.since]
                .into_iter()
                .for_each(&mut add);
        }
        hash
    }
}
