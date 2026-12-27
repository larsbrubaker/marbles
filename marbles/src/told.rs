//! What each thing that happens in the simulation is to the people playing: a sound, a word, a
//! spark, and for a finish the record. `run` hands over the events of each tick.

use crate::gremlin::Trick;
use crate::knockout::NAMES;
use crate::mode::Mode;
use crate::run::{Hit, Session, Sound, Spark, Stage, Word, HARD, WORD};
use crate::sim::Event;

impl Session {
    pub(crate) fn on_event(&mut self, who: usize, event: Event, sound: &mut Sound) {
        // An empty lobby still has a marble in its world, that nobody sees. And a lobby is not a
        // race: rolling through a checkpoint there means nothing.
        let race = matches!(event, Event::Checkpoint(_) | Event::Finish);
        if who >= self.seats.len() || (race && self.stage == Stage::Lobby) {
            return;
        }
        if let Event::Out(by) = event {
            return self.knocked_out(by, sound);
        }
        if let Event::Boom(at) = event {
            return self.boomed(who, at, sound);
        }
        if let Event::Goal(own) = event {
            return self.scored(who, own, sound);
        }
        if matches!(self.mode, Mode::Big(_)) {
            // Only where the ball has got to counts.
            if matches!(event, Event::Checkpoint(_)) {
                return;
            }
            self.on_the_hill(event, sound);
        }
        if matches!(self.mode, Mode::Tether(_)) {
            // What happens to one happens to all.
            match event {
                Event::Checkpoint(_) => self.tell_all("CHECKPOINT", WORD),
                Event::Fell if self.stage == Stage::Play => self.tell_all("OFF!", 0.9),
                Event::Finish => {
                    self.seats[who].word = Word::new("FINISH!", 1.6);
                    self.seats[who].hits.push(Hit::Finish);
                    return sound.hits.push(Hit::Checkpoint);
                }
                _ => {}
            }
        }
        let before = sound.hits.len();
        self.happened(who, event, sound);
        self.seats[who].hits.extend(&sound.hits[before..]);
    }

    /// What happens to the big ball happens to all.
    fn on_the_hill(&mut self, event: Event, sound: &mut Sound) {
        let (word, hit, speed) = match event {
            Event::Opened(_) => ("BRIDGE DOWN!", Hit::Checkpoint, 6.0),
            Event::Held(_) => ("HELD!", Hit::Checkpoint, 8.0),
            Event::Cradled(_) => ("HOME!", Hit::Checkpoint, 12.0),
            Event::Sent(_) => ("", Hit::Knock(0.6), 5.0),
            Event::Gone(_) => ("", Hit::Knock(0.2), 5.0),
            _ => return,
        };
        let (Event::Opened(at)
        | Event::Held(at)
        | Event::Cradled(at)
        | Event::Sent(at)
        | Event::Gone(at)) = event
        else {
            return;
        };
        self.sparks.push(Spark {
            at,
            speed,
            age: 0.0,
        });
        sound.hits.push(hit);
        if !word.is_empty() {
            self.tell_all(word, WORD);
            for seat in &mut self.seats {
                seat.hits.push(hit);
            }
        }
    }

    fn happened(&mut self, who: usize, event: Event, sound: &mut Sound) {
        match event {
            Event::Knock(speed) => {
                // The road itself knocks a little at every landing; below this it is not heard.
                let hard = ((speed - 1.2) / 7.0).clamp(0.0, 1.0);
                if hard > 0.0 {
                    sound.hits.push(Hit::Knock(hard));
                }
            }
            Event::Burst(share) => sound.hits.push(Hit::Burst(share)),
            Event::Fell => {
                sound.hits.push(Hit::Fell);
                self.seats[who].word = Word::new("OFF!", 0.9);
                self.seats[who].fall_age = 0.0;
            }
            Event::Back => {
                // It moved in one step: nothing is drawn in between.
                let m = &mut self.seats[who].marble;
                m[0] = m[1];
                if who == self.me {
                    self.hands.level();
                }
            }
            Event::Checkpoint(_) => {
                sound.hits.push(Hit::Checkpoint);
                let ahead = self.ahead().map(|s| format!("{s:.1} AHEAD"));
                let word = ahead.as_deref().unwrap_or("CHECKPOINT");
                self.seats[who].word = Word::new(word, WORD);
            }
            // `on_event` has had it.
            Event::Out(_) | Event::Goal(_) | Event::Boom(_) => {}
            // `on_the_hill` has.
            Event::Opened(_)
            | Event::Held(_)
            | Event::Cradled(_)
            | Event::Sent(_)
            | Event::Gone(_) => {}
            Event::Lifted => {
                sound.hits.push(Hit::Burst(0.0));
                self.seats[who].word = Word::new("CATCH UP!", 1.2);
            }
            Event::Lit => {
                sound.hits.push(Hit::Burst(0.0));
                self.seats[who].word = Word::new("HOT!", 0.8);
                let (at, speed, age) = (self.sim.marble(who).at, 4.0, 0.0);
                self.sparks.push(Spark { at, speed, age });
            }
            Event::Grabbed => {
                sound.hits.push(Hit::Checkpoint);
                self.seats[who].word = Word::new("BRING IT HOME!", 1.4);
            }
            Event::Returned => {
                sound.hits.push(Hit::Checkpoint);
                self.seats[who].word = Word::new("SAVED!", 1.0);
            }
            Event::Snapped(at) => {
                sound.hits.push(Hit::Knock(1.0));
                let (speed, age) = (8.0, 0.0);
                self.sparks.push(Spark { at, speed, age });
            }
            Event::Trick(trick, at) => {
                sound.hits.push(match trick {
                    Trick::Bump => Hit::Burst(1.0),
                    Trick::Grease => Hit::Burst(0.0),
                    Trick::Crab | Trick::Drop => Hit::Knock(0.4),
                    Trick::Bell => Hit::Bell,
                });
                if trick == Trick::Bell {
                    self.rung = 1.0;
                    self.tell_all("DING DONG!", 0.9);
                }
                if matches!(trick, Trick::Bump | Trick::Bell) {
                    let (speed, age) = (8.0, 0.0);
                    self.sparks.push(Spark { at, speed, age });
                }
            }
            Event::Met(at, speed) => {
                if speed > HARD {
                    self.sparks.push(Spark {
                        at,
                        speed,
                        age: 0.0,
                    });
                }
            }
            Event::Took(power) => {
                sound.hits.push(Hit::Checkpoint);
                self.seats[who].word = Word::new(power.name(), 1.2);
                let (at, speed, age) = (self.sim.marble(who).at, 6.0, 0.0);
                self.sparks.push(Spark { at, speed, age });
            }
            Event::Bumped(at) => {
                sound.hits.push(Hit::Knock(0.9));
                let (speed, age) = (5.0, 0.0);
                self.sparks.push(Spark { at, speed, age });
            }
            Event::Bounced => sound.hits.push(Hit::Burst(0.4)),
            Event::Finish => {
                sound.hits.push(Hit::Finish);
                if self.seats.len() > 1 {
                    let place = self.seats.iter().filter(|s| s.place.is_some()).count();
                    self.seats[who].place = Some(place);
                    self.seats[who].word = Word::new("FINISH!", 1.6);
                    if place == 0 && self.is_pack() {
                        let name = NAMES[self.seats[who].color % NAMES.len()];
                        self.tell_all(&format!("{name} WINS!"), 1.8);
                    }
                    self.end_if_all_in();
                    return;
                }
                let time = self.sim.state(0).clock();
                let steering = self.steering();
                let t = self.record.tally_mut(self.mode, steering);
                t.finishes += 1;
                self.best_yet = t.best.is_none_or(|b| time < b);
                if self.best_yet {
                    t.best = Some(time);
                }
                self.leave_ghost(time);
                self.stage = Stage::Done;
                self.stage_age = 0.0;
                self.seats[0].word = None;
            }
        }
    }
}
