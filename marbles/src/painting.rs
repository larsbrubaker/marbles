//! A match of Wet Paint around the ticks `sim` runs: ninety seconds, everyone for themselves, and
//! at the bell the most floor wins. The points are hundredths of the floor. The bots are here too.

use glam::Vec2;

use crate::knockout::NAMES;
use crate::paint::{counts, middle, ACROSS, ALONG};
use crate::pitch::{self, HALF};
use crate::run::{Hit, Session, Sound, Stage, Word, COUNT, HZ};
use crate::sim::{Command, Sim};
use crate::teams::{Clock, AFTER};

/// Ticks on the clock.
pub const LENGTH: u32 = HZ * 90;
/// How many play when only one of them is a person.
const COMPANY: usize = 4;

impl Session {
    pub(crate) fn start_painting(&mut self) {
        if self.is_solo() {
            self.fill(COMPANY);
        }
        self.bout.scores = vec![0; self.seats.len()];
        self.bout.clock = Clock {
            left: LENGTH,
            ..Clock::default()
        };
        self.sim = Sim::painting(self.seats.len());
        self.rest_marbles();
        self.count = 3.0 * COUNT;
        self.say_count();
    }

    /// Runs the clock and counts the floor, and ends the match at the bell.
    pub(crate) fn paint_on(&mut self, sound: &mut Sound) {
        let clock = &mut self.bout.clock;
        if clock.done {
            clock.over += 1;
            if clock.over < AFTER {
                return;
            }
            let (each, _) = self.sim.covered();
            for (seat, own) in self.seats.iter_mut().zip(&each) {
                seat.place = Some(each.iter().filter(|c| *c > own).count());
                seat.word = None;
            }
            self.bout.shout = None;
            self.stage = Stage::Done;
            self.stage_age = 0.0;
            return;
        }
        if self.count > 0.0 {
            return;
        }
        clock.left = clock.left.saturating_sub(1);
        let left = clock.left;
        if left > 0 && left <= 10 * HZ && left.is_multiple_of(HZ) {
            self.bout.shout = Word::new(&(left / HZ).to_string(), 0.8);
            sound.hits.push(Hit::Knock(0.4));
        }
        if left > 0 && !left.is_multiple_of(10) {
            return;
        }
        let (each, all) = self.sim.covered();
        for (score, own) in self.bout.scores.iter_mut().zip(&each) {
            *score = (own * 100 + all / 2) / all;
        }
        if left > 0 {
            return;
        }
        let most = each.iter().max().copied().unwrap_or(0);
        let mut at_most = (0..each.len()).filter(|i| each[*i] == most);
        let best = at_most.next().filter(|_| at_most.next().is_none());
        (self.bout.clock.done, self.bout.clock.winner) = (true, best);
        self.sim.settle();
        sound.hits.push(Hit::Finish);
        let Some(best) = best else {
            self.bout.shout = Word::new("DRAW!", AFTER as f32 / HZ as f32);
            return;
        };
        let what = format!("{} WINS!", NAMES[self.seats[best].color % 8]);
        self.bout.shout = Word::new(&what, AFTER as f32 / HZ as f32);
        self.seats[best].word = Word::new("WINNER!", 2.0);
        self.seats[best].hits.push(Hit::Finish);
    }
}

/// Whether a square is worth `who`'s while: more if it is somebody else's.
fn worth(sim: &Sim, who: usize, i: usize) -> f32 {
    match sim.painted(i) {
        _ if !counts(i) => 0.0,
        None => 1.0,
        Some(by) if by == who => 0.0,
        Some(_) => 1.25,
    }
}

/// Someone to paint against: it makes for the best patch near it that is not its own yet, and
/// bursts across the open now and then.
pub fn command(sim: &Sim, who: usize) -> Command {
    let state = sim.state(who);
    let at = pitch::local(sim.marble(who).at.truncate());
    let v = pitch::local(sim.velocity(who).truncate());
    let ahead = v.normalize_or_zero();
    // Patches of five squares by five.
    let patch = |x: usize, y: usize| {
        let mut sum = 0.0;
        for dy in 0..5 {
            for dx in 0..5 {
                sum += worth(sim, who, (y * 5 + dy) * ALONG + (x * 4 + dx).min(ALONG - 1));
            }
        }
        sum
    };
    let mut best = (f32::MIN, Vec2::ZERO);
    for y in 0..ACROSS / 5 {
        for x in 0..ALONG / 4 {
            let to = middle((y * 5 + 2) * ALONG + (x * 4 + 2).min(ALONG - 1));
            let off = to - at;
            // Each has its own corner of the floor it likes a little better.
            let liking = ((x * 7 + y * 3 + who * 5) % 9) as f32 * 0.25;
            let turn = 2.5 * ahead.dot(off.normalize_or_zero());
            let score = patch(x, y) + liking + turn - 2.6 * off.length();
            if score > best.0 {
                best = (score, off);
            }
        }
    }
    let mut way = best.1.normalize_or_zero();
    for post in pitch::Contest::Paint.posts() {
        let off = at - post;
        if off.length() < 1.0 && way.dot(off) < 0.0 {
            way = (way + off.normalize_or_zero().perp()).normalize_or_zero();
        }
    }
    let open = (at + way * 2.5).abs().cmplt(HALF - 0.5).all();
    let beat = (state.tick + who as u32 * 53) % 200 < 10;
    let full = 24 + (who as u32 % 3) * 6;
    let winding = state.wind > 0 && state.wind < full;
    let push = pitch::world(way);
    if winding || (state.wind == 0 && beat && open) {
        return Command::new(push, true);
    }
    Command::new(push * 0.8, false)
}
