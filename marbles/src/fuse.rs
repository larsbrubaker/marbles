//! Short Fuse: hot potato on the Knockout arena's floor. One marble is lit, rolls a little faster
//! than the rest, and lights whoever it touches instead. When the fuse runs out, whoever has it is
//! out, and another is lit, on a shorter one. How long each burns and who is lit first come from
//! the round's number, so every machine has the same; nobody is shown it, only the beat, which
//! quickens. `knockout` runs the match around it.

use glam::Vec2;

use crate::arena;
use crate::course::MARBLE_R;
use crate::sim::{Event, Sim, HZ};

/// Ticks from GO to the first lighting, and from a boom to the next.
const FIRST: u32 = HZ;
const NEXT: u32 = HZ * 3 / 2;
/// The longest a round's first fuse burns, how much less each after it, and the least, in ticks.
const LONGEST: u32 = HZ * 20;
const LESS: u32 = HZ * 5 / 2;
const LEAST: u32 = HZ * 9;
/// How near two marbles' middles come when they touch.
const TOUCH: f32 = 2.0 * MARBLE_R + 0.04;
/// Ticks it cannot be handed on again, and not back to whoever handed it over.
const HELD: u32 = 12;
const BACK: u32 = 50;
/// How far a boom reaches, and how hard it throws, m/s.
const REACH: f32 = 2.6;
const THROW: f32 = 6.0;
/// How much harder a lit marble is pushed.
pub(crate) const FASTER: f32 = 1.16;

/// Who is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lit {
    pub who: usize,
    /// Who handed it over, if anyone did, and the tick it was.
    pub from: Option<usize>,
    pub since: u32,
    /// The tick it goes off.
    pub boom: u32,
}

/// A round's fuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fuse {
    round: u32,
    /// How many have gone off.
    booms: u32,
    /// The tick the next is lit; none before GO, or once the round is won.
    pub due: Option<u32>,
    pub lit: Option<Lit>,
}

impl Fuse {
    pub fn new(round: u32) -> Fuse {
        Fuse {
            round,
            booms: 0,
            due: None,
            lit: None,
        }
    }

    pub fn go(&mut self, tick: u32) {
        if self.lit.is_none() {
            self.due.get_or_insert(tick + FIRST);
        }
    }

    pub fn settle(&mut self) {
        self.due = None;
        self.lit = None;
    }

    fn lot(&self) -> u32 {
        let mut x = self.round.wrapping_mul(0x9E37_79B9) ^ self.booms.wrapping_mul(0x85EB_CA6B);
        for _ in 0..3 {
            x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D) ^ 0x3A7;
        }
        x ^ (x >> 13)
    }
}

/// Whether a fuse with `left` ticks to burn is heard on this one: every two thirds of a second
/// at first, and ten times a second at the end.
pub fn beats(left: u32) -> bool {
    let (mut at, mut gap) = (0, 6);
    while at < left {
        at += gap;
        gap = (6 + at / 12).min(40);
    }
    at == left
}

impl Sim {
    /// `players` marbles for this round of Short Fuse. The floor stays, and the fallen come back.
    pub fn fused(players: usize, round: u32) -> Sim {
        let mut sim = Sim::arena(players, None);
        sim.fuse = Some(Fuse::new(round));
        sim
    }

    pub fn lit(&self) -> Option<Lit> {
        self.fuse.as_ref()?.lit
    }

    pub fn is_lit(&self, who: usize) -> bool {
        self.lit().is_some_and(|l| l.who == who)
    }

    /// The fuse's part of a tick.
    pub(crate) fn burn(&mut self) {
        let tick = self.tick;
        let Some(fuse) = &self.fuse else { return };
        let inside = |sim: &Sim, i: usize| !sim.state(i).out;
        let Some(mut lit) = fuse.lit else {
            let all: Vec<usize> = (0..self.players()).filter(|i| inside(self, *i)).collect();
            if fuse.due.is_none_or(|due| tick < due) || all.len() < 2 {
                return;
            }
            let lot = fuse.lot();
            let who = all[lot as usize % all.len()];
            let most = LONGEST.saturating_sub(LESS * fuse.booms).max(LEAST);
            // The last quarter of it is chance.
            let burns = most * 3 / 4 + (lot >> 12) % (most / 4);
            let lit = Lit {
                who,
                from: None,
                since: tick,
                boom: tick + burns,
            };
            self.light(Some(lit));
            self.events.push((who, Event::Lit));
            return;
        };
        if tick >= lit.boom {
            return self.boom(lit.who);
        }
        if tick - lit.since < HELD || self.state(lit.who).falling() {
            return;
        }
        let at = self.marble(lit.who).at;
        let far = |i: usize| self.marble(i).at.distance(at);
        let next = (0..self.players())
            .filter(|i| *i != lit.who && inside(self, *i) && !self.state(*i).falling())
            .filter(|i| lit.from != Some(*i) || tick - lit.since >= BACK)
            .filter(|i| far(*i) < TOUCH)
            .min_by(|a, b| far(*a).total_cmp(&far(*b)));
        if let Some(who) = next {
            lit.from = Some(lit.who);
            lit.who = who;
            lit.since = tick;
            self.light(Some(lit));
            self.events.push((who, Event::Lit));
        }
    }

    fn light(&mut self, lit: Option<Lit>) {
        if let Some(fuse) = &mut self.fuse {
            fuse.lit = lit;
        }
    }

    /// It goes off: `who` is out, and all near are thrown back.
    fn boom(&mut self, who: usize) {
        let tick = self.tick;
        if let Some(fuse) = &mut self.fuse {
            fuse.lit = None;
            fuse.booms += 1;
            fuse.due = Some(tick + NEXT);
        }
        let at = self.marble(who).at;
        for other in (0..self.players()).filter(|o| *o != who) {
            let away = (self.marble(other).at - at).truncate();
            let far = away.length();
            if far < REACH && !self.state(other).falling() && !self.state(other).out {
                let way = away.try_normalize().unwrap_or(Vec2::X);
                self.kick(other, way * THROW * (1.0 - 0.6 * far / REACH));
            }
        }
        // Nothing is left of it to see, so it goes at once.
        let state = &mut self.marbles[who].state;
        state.out = true;
        state.wind = 0;
        state.fell_at = Some(tick.saturating_sub(crate::sim::BACK_AFTER));
        self.put_out(who);
        self.events
            .push((who, Event::Boom(at.with_z(at.z.max(arena::TOP)))));
    }

    /// `hash` with the fuse.
    pub(crate) fn hash_fuse(&self, mut hash: u64) -> u64 {
        let Some(fuse) = &self.fuse else { return hash };
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        add(fuse.round);
        add(fuse.booms);
        add(fuse.due.unwrap_or(0));
        if let Some(l) = fuse.lit {
            let from = l.from.map_or(99, |f| f as u32);
            [l.who as u32, from, l.since, l.boom]
                .into_iter()
                .for_each(&mut add);
        }
        hash
    }
}
