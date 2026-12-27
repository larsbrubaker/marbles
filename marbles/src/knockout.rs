//! A match of Knockout around the rounds `sim` runs: a point for each marble you knock off, two
//! for being the last one rolling, and first to ten with nobody level wins. Everyone shares one
//! picture. One player alone gets three bots to play with. Short Fuse (`fuse`) is the same match with
//! other points: one each for everyone still in when the fuse goes off, and two for the last.

use glam::Vec3;

use crate::fuse::beats;
use crate::mode::Mode;
use crate::run::{Hit, Session, Sound, Spark, Stage, Word, COUNT, HZ};
use crate::sim::Sim;
use crate::teams::Clock;

/// The points that win a match, and what the last marble rolling is worth.
pub const FIRST_TO: u32 = 10;
pub const LAST: u32 = 2;
/// Ticks between a round's end and the next one's count.
const BETWEEN: u32 = HZ * 5 / 2;
/// How many play when only one of them is a person.
const COMPANY: usize = 4;

/// What each colour is called, in the order of `look::COLORS`.
pub const NAMES: [&str; 8] = [
    "CYAN", "RED", "YELLOW", "PURPLE", "GREEN", "ORANGE", "PINK", "BLUE",
];

#[derive(Clone, Debug, Default)]
pub struct Bout {
    /// Rounds begun since this page opened: each number's floor falls its own way.
    pub round: u32,
    /// By seat.
    pub scores: Vec<u32>,
    /// What the whole room is told.
    pub shout: Option<Word>,
    /// A match between teams.
    pub clock: Clock,
    /// Ticks a run together took, once it is over (`together`).
    pub took: Option<u32>,
    /// Ticks since the round was won.
    pub(crate) over: Option<u32>,
}

impl Bout {
    /// Whether the round is won, and the next one near.
    pub fn is_over(&self) -> bool {
        self.over.is_some() || self.clock.done
    }

    /// Which place a seat has, from 0; those level share one.
    pub fn place(&self, who: usize) -> usize {
        let own = self.scores.get(who);
        self.scores.iter().filter(|s| Some(*s) > own).count()
    }

    /// Whose match it is, once it is anyone's.
    pub fn champion(&self) -> Option<usize> {
        let best = *self.scores.iter().max()?;
        let mut at_best = (0..self.scores.len()).filter(|i| self.scores[*i] == best);
        let first = at_best.next()?;
        (best >= FIRST_TO && at_best.next().is_none()).then_some(first)
    }
}

impl Session {
    /// Starts a match for those in their seats, with bots if there is only one of them.
    pub(crate) fn start_match(&mut self) {
        // Hot potato with two is only tag.
        let few = self.mode == Mode::Fuse && self.seats.len() < 3;
        if self.is_solo() || few {
            self.fill(COMPANY);
        }
        self.bout.scores = vec![0; self.seats.len()];
        self.next_round();
    }

    /// Has bots, in colours nobody has, make it up to `many`.
    pub(crate) fn fill(&mut self, many: usize) {
        let mut colors: Vec<usize> = self.seats.iter().map(|s| s.color).collect();
        let people = colors.len();
        let free: Vec<usize> = (1..8).chain([0]).filter(|c| !colors.contains(c)).collect();
        colors.extend(free.iter().take(many.saturating_sub(people)));
        self.seat(&colors);
        for seat in &mut self.seats[people..] {
            seat.bot = true;
        }
    }

    fn next_round(&mut self) {
        self.bout.round += 1;
        self.hands.level();
        self.bout.over = None;
        self.sim = match self.mode {
            Mode::Fuse => Sim::fused(self.seats.len(), self.bout.round),
            _ => Sim::arena(self.seats.len(), Some(self.bout.round)),
        };
        self.rest_marbles();
        self.count = 3.0 * COUNT;
        self.say_count();
    }

    /// `who` is out, and whose doing it was.
    pub(crate) fn knocked_out(&mut self, by: Option<usize>, sound: &mut Sound) {
        let Some(by) = by.filter(|_| self.bout.over.is_none()) else {
            return;
        };
        self.bout.scores[by] += 1;
        self.seats[by].word = Word::new("KNOCKOUT!", 1.2);
        self.seats[by].hits.push(Hit::Checkpoint);
        sound.hits.push(Hit::Checkpoint);
    }

    /// The fuse went off on `who`: a point for everyone still in.
    pub(crate) fn boomed(&mut self, who: usize, at: Vec3, sound: &mut Sound) {
        for hit in [Hit::Burst(1.0), Hit::Knock(1.0), Hit::Fell] {
            sound.hits.push(hit);
            self.seats[who].hits.push(hit);
        }
        self.seats[who].word = Word::new("BOOM!", 1.2);
        self.seats[who].fall_age = 0.0;
        for up in [0.0, 0.5, 1.0] {
            let at = at + Vec3::Z * up;
            let (speed, age) = (12.0, 0.0);
            self.sparks.push(Spark { at, speed, age });
        }
        for i in 0..self.seats.len() {
            self.bout.scores[i] += u32::from(!self.sim.state(i).out);
        }
    }

    /// The burning fuse's beat, for the room and for the phone of whoever has it.
    pub(crate) fn beat(&mut self, sound: &mut Sound) {
        let Some(lit) = self.sim.lit() else { return };
        let left = lit.boom.saturating_sub(self.sim.state(lit.who).tick);
        if beats(left) {
            let near = 1.0 - (left as f32 / (12 * HZ) as f32).min(1.0);
            sound.hits.push(Hit::Tick(near));
            if let Some(seat) = self.seats.get_mut(lit.who) {
                seat.hits.push(Hit::Tick(near));
            }
        }
    }

    /// Ends the round when one marble or none is left, and the match when it is won.
    pub(crate) fn judge(&mut self, sound: &mut Sound) {
        if self.stage != Stage::Play {
            return;
        }
        match self.mode {
            Mode::Knockout | Mode::Fuse => {}
            Mode::Tether(_) => return self.gather_in(sound),
            Mode::Big(_) if self.sim.climbed().1 => return self.made_it(sound),
            Mode::Big(_) => return,
            Mode::Paint => return self.paint_on(sound),
            Mode::Team(contest) => return self.time(contest, sound),
            _ => return,
        }
        if let Some(over) = &mut self.bout.over {
            *over += 1;
            if *over < BETWEEN {
                return;
            }
            if self.bout.champion().is_none() {
                return self.next_round();
            }
            for who in 0..self.seats.len() {
                self.seats[who].place = Some(self.bout.place(who));
                self.seats[who].word = None;
            }
            self.bout.shout = None;
            self.stage = Stage::Done;
            self.stage_age = 0.0;
            return;
        }
        let mut left = (0..self.seats.len()).filter(|i| !self.sim.state(*i).out);
        let (last, more) = (left.next(), left.next().is_some());
        if more {
            return;
        }
        self.bout.over = Some(0);
        self.sim.settle();
        sound.hits.push(Hit::Finish);
        let what = match last {
            Some(who) => {
                self.bout.scores[who] += LAST;
                self.seats[who].word = Word::new("WINNER!", 2.0);
                self.seats[who].hits.push(Hit::Finish);
                format!("{} WINS!", NAMES[self.seats[who].color % 8])
            }
            None => "DRAW!".to_string(),
        };
        self.bout.shout = Word::new(&what, BETWEEN as f32 / HZ as f32);
    }
}
