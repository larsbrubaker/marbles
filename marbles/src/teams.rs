//! A match between two teams around the ticks `sim` runs: three minutes on the clock, the first
//! to three cores or five goals ends it sooner, and level at the bell the next one wins,
//! if it comes within a minute. Bots
//! make the teams up to two each, and even.

use crate::knockout::NAMES;
use crate::pitch::{team, Contest};
use crate::run::{Hit, Session, Sound, Stage, Word, COUNT, HZ};
use crate::sim::Sim;

/// Ticks on the clock.
pub const LENGTH: u32 = HZ * 180;
/// Ticks past the bell for the next one to win: then it is a draw.
const LATEST: u32 = HZ * 60;
/// Each team's colour, by its number in `look::COLORS`.
pub const COLORS: [usize; 2] = [0, 1];
/// The fewest who play.
const FEWEST: usize = 4;
/// Ticks between the end and the result.
pub(crate) const AFTER: u32 = HZ * 5 / 2;

impl Contest {
    /// The points that end it before the bell.
    pub fn enough(self) -> u32 {
        match self {
            Contest::Heist => 3,
            Contest::Football => 5,
            Contest::Paint => u32::MAX,
        }
    }
}

/// How a match between teams stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    /// Ticks left before the bell.
    pub left: u32,
    /// Whether it is over, and whose it is: nobody's if it was a draw.
    pub done: bool,
    pub winner: Option<usize>,
    /// Ticks past the bell, while it is level.
    pub(crate) late: u32,
    /// Ticks since it was won.
    pub(crate) over: u32,
}

impl Session {
    pub(crate) fn start_contest(&mut self, contest: Contest) {
        let people = self.seats.len();
        self.fill(people.max(FEWEST).next_multiple_of(2));
        // Whoever has a team's colour plays for it.
        if self.seats[0].color == COLORS[1] {
            let mut who: Vec<_> = self.seats.iter().map(|s| (s.color, s.bot)).collect();
            who.swap(0, 1);
            let colors: Vec<usize> = who.iter().map(|w| w.0).collect();
            self.seat(&colors);
            for (seat, (_, bot)) in self.seats.iter_mut().zip(who) {
                seat.bot = bot;
            }
        }
        self.bout.scores = vec![0; self.seats.len()];
        self.sim = Sim::pitch(contest, self.seats.len());
        self.bout.clock = Clock {
            left: LENGTH,
            ..Clock::default()
        };
        self.rest_marbles();
        self.count = 3.0 * COUNT;
        self.say_count();
    }

    /// Runs the clock, and ends the match when it is won.
    pub(crate) fn time(&mut self, contest: Contest, sound: &mut Sound) {
        let goals = self.sim.goals();
        let clock = &mut self.bout.clock;
        if clock.done {
            clock.over += 1;
            if clock.over == AFTER {
                for (who, seat) in self.seats.iter_mut().enumerate() {
                    // Nobody came first in a draw.
                    seat.place = clock.winner.map(|w| usize::from(w != team(who)));
                    seat.word = None;
                }
                self.bout.shout = None;
                self.stage = Stage::Done;
                self.stage_age = 0.0;
            }
            return;
        }
        if self.count > 0.0 {
            return;
        }
        // It stands still while a goal is cheered.
        if !self.sim.is_kick_off_near() && clock.left > 0 {
            clock.left -= 1;
            let left = clock.left;
            if left == 0 && goals[0] == goals[1] {
                self.bout.shout = Word::new("NEXT ONE WINS", 2.0);
                sound.hits.push(Hit::Checkpoint);
            } else if left < 10 * HZ && left.is_multiple_of(HZ) && left > 0 {
                self.bout.shout = Word::new(&(left / HZ).to_string(), 0.8);
                sound.hits.push(Hit::Knock(0.4));
            }
        } else if clock.left == 0 {
            clock.late += 1;
        }
        let best = usize::from(goals[1] > goals[0]);
        let ahead = goals[best] > goals[1 - best];
        if ahead && (self.bout.clock.left == 0 || goals[best] >= contest.enough()) {
            (self.bout.clock.done, self.bout.clock.winner) = (true, Some(best));
            self.sim.settle();
            let what = format!("{} WINS!", NAMES[COLORS[best]]);
            self.bout.shout = Word::new(&what, AFTER as f32 / HZ as f32);
            sound.hits.push(Hit::Finish);
            for (who, seat) in self.seats.iter_mut().enumerate() {
                if team(who) == best {
                    seat.word = Word::new("WINNER!", 2.0);
                    seat.hits.push(Hit::Finish);
                }
            }
        } else if self.bout.clock.late >= LATEST {
            self.bout.clock.done = true;
            self.sim.settle();
            self.bout.shout = Word::new("DRAW!", AFTER as f32 / HZ as f32);
            sound.hits.push(Hit::Finish);
        }
    }

    /// `who`'s team scored, by their `own` doing or the other team's.
    pub(crate) fn scored(&mut self, who: usize, own: bool, sound: &mut Sound) {
        let color = COLORS[team(who)];
        self.bout.shout = Word::new(&format!("{} SCORES!", NAMES[color]), 1.8);
        if own {
            self.bout.scores[who] += 1;
            self.seats[who].word = Word::new("GOAL!", 1.6);
            self.seats[who].hits.push(Hit::Finish);
        }
        sound.hits.push(Hit::Finish);
    }
}
