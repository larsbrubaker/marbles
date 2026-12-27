//! A session's frames and ticks: a frame reads this device's hands and says how many ticks are
//! due; a tick asks what each player says (`said`) and runs on from that alone (`run_tick`), so
//! that friends' devices told the same run the same game (`friends`).

use glam::Vec2;

use crate::arena;
use crate::bot;
use crate::fuse_bot;
use crate::hands::Finger;
use crate::look;
use crate::mode::Mode;
use crate::run::{Hit, Session, Sound, Stage, Word, COUNT, HZ, SPARK};
use crate::sim::Command;
use crate::team_bot;
use crate::turns::Note;

/// How fast a correction fades, per second.
const FADE: f32 = 12.0;

impl Session {
    /// Runs on by a frame of `dt` seconds and says what should be heard.
    pub fn advance(
        &mut self,
        dt: f32,
        fingers: &[Finger],
        tilt: Option<(f64, f64)>,
        size: Vec2,
    ) -> Sound {
        let ticks = self.read(dt, fingers, tilt, size);
        let mut sound = Sound::default();
        for _ in 0..ticks {
            self.tick(&mut sound);
        }
        self.look_on(dt.clamp(0.0, 0.1), &mut sound);
        sound
    }

    /// A frame's beginning: reads this device's hands, and says how many ticks are due.
    pub(crate) fn read(
        &mut self,
        dt: f32,
        fingers: &[Finger],
        tilt: Option<(f64, f64)>,
        size: Vec2,
    ) -> u32 {
        // A tab back from the background does not play the time it missed.
        self.frame += (dt.min(1.0) - self.frame) * 0.05;
        let dt = dt.clamp(0.0, 0.1);
        self.turn(size);
        if !self.party && !self.watching {
            let hand = self.hands.read(fingers, tilt, size, dt);
            if let Some(own) = self.seats.get_mut(self.me) {
                own.hand = hand;
            }
        }
        for seat in &mut self.seats {
            seat.hits.clear();
        }
        self.ticks.advance(f64::from(dt))
    }

    /// Runs exactly one tick with every seat's `hand` as it stands, the first's included: how a
    /// test or a tool plays, a frame at a time.
    pub fn step(&mut self) -> Sound {
        let mut sound = Sound::default();
        for seat in &mut self.seats {
            seat.hits.clear();
        }
        self.tick(&mut sound);
        // The picture is this tick's own, not one between two.
        for seat in &mut self.seats {
            seat.marble[0] = seat.marble[1];
        }
        self.toys[0] = self.toys[1].clone();
        self.things[0] = self.things[1].clone();
        self.look_on(1.0 / HZ as f32, &mut sound);
        sound
    }

    pub(crate) fn tick(&mut self, sound: &mut Sound) {
        if self.is_over() {
            return self.rest_marbles();
        }
        let said = self.said();
        if self.told {
            let away = self.seats.iter().map(|s| s.away).collect();
            let used = self.seats.iter().map(|s| s.used).collect();
            self.notes.push(Note::Tick {
                said: said.clone(),
                away,
                used,
            });
        }
        self.run_tick(&said, sound);
        if self.told && self.sim.tick.is_multiple_of(HZ) {
            self.notes.push(Note::Check(self.sim.hash() as u32));
        }
    }

    /// What each player's hands say this tick; nothing for a bot, which every device works out.
    fn said(&mut self) -> Vec<Command> {
        let mut said = Vec::with_capacity(self.seats.len());
        for i in 0..self.seats.len() {
            let push = self.way(self.seats[i].hand.0);
            let s = &mut self.seats[i];
            said.push(if s.bot {
                Command::default()
            } else if self.remote >> s.color & 1 == 1 {
                s.take()
            } else {
                Command::new(push, s.hand.1)
            });
        }
        said
    }

    /// What everyone's marble is told this tick, bots' and all, from what the players said.
    pub(crate) fn commands(&self, said: &[Command]) -> Vec<Command> {
        let playing = self.stage != Stage::Choose && self.count <= 0.0;
        let mut commands: Vec<Command> = self
            .seats
            .iter()
            .enumerate()
            .map(|(i, s)| match (playing, s.bot) {
                // Once a round is won nobody meddles with its winner.
                (true, _) if self.bout.is_over() && self.sim.state(i).out => Command::default(),
                (true, true) => match self.mode.pitch() {
                    Some(contest) => team_bot::command(&self.sim, i, contest),
                    None if self.mode == Mode::Fuse => fuse_bot::command(&self.sim, i),
                    None => bot::command(&self.sim, i),
                },
                (true, false) => said.get(i).copied().unwrap_or_default(),
                (false, _) => Command::default(),
            })
            .collect();
        if matches!(self.mode, Mode::Tether(_)) {
            self.echo(&mut commands);
        }
        commands
    }

    /// Runs one tick from what the players said: the same on every device that is told the same.
    pub(crate) fn run_tick(&mut self, said: &[Command], sound: &mut Sound) {
        if self.is_over() {
            return self.rest_marbles();
        }
        let commands = self.commands(said);
        if self.count > 0.0 {
            let was = (self.count / COUNT).ceil();
            self.count = (self.count - 1.0 / HZ as f32).max(0.0);
            if self.count < 1e-4 {
                self.count = 0.0;
            }
            if (self.count / COUNT).ceil() < was {
                self.say_count();
            }
        }
        let race = self.stage == Stage::Play && self.mode.is_race();
        let waiting = race && self.is_solo() && self.sim.state(0).started.is_none();
        self.sim.step(&commands);
        if waiting && self.sim.state(0).started.is_some() {
            let way = self.steering();
            self.record.tally_mut(self.mode, way).runs += 1;
        }
        self.trail();
        self.moved();
        for (who, event) in self.sim.take_events() {
            self.on_event(who, event, sound);
        }
        if self.sim.floor.is_some() && arena::tiles().any(|t| self.sim.tile_left(t) == 0) {
            sound.hits.push(Hit::Knock(0.5));
        }
        self.beat(sound);
        self.judge(sound);
        if self.told || self.online.is_some() {
            self.end_if_all_in();
            self.hurry_in();
        }
    }

    /// Everything is where the tick just run has put it, and was where it was before.
    pub(crate) fn moved(&mut self) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.marble = [seat.marble[1], self.sim.marble(i)];
        }
        let now = self.sim.toys();
        self.toys[0] = std::mem::replace(&mut self.toys[1], now);
        let now = self.sim.things();
        self.things[0] = std::mem::replace(&mut self.things[1], now);
    }

    /// Which way up the picture is on a screen of `size`.
    pub fn turn(&mut self, size: Vec2) {
        self.turned = !self.party && self.mode.pitch().is_some() && size.x < size.y;
    }

    /// A push on the screen as one in the world.
    pub fn way(&self, push: Vec2) -> Vec2 {
        // Up a turned picture is along the pitch, toward the other team's end.
        let push = if self.turned { -push.perp() } else { push };
        look::to_world(push)
    }

    /// The cameras and the words, `dt` seconds on.
    pub(crate) fn look_on(&mut self, dt: f32, sound: &mut Sound) {
        self.seconds += dt;
        self.stage_age += dt;
        self.haunt();
        self.rung = (self.rung - dt).max(0.0);
        self.keep_time(dt);
        for i in 0..self.seats.len() {
            // Only the fastest is heard: the rest would be a drone.
            let state = self.sim.state(i);
            if state.grounded && !state.falling() && !self.is_over() {
                let roll = (self.sim.velocity(i).length() / 9.0).min(1.0);
                if roll > sound.roll {
                    (sound.roll, sound.on) = (roll, self.sim.ground(i));
                }
            }
            // Off the edge, the camera watches the marble go rather than going with it.
            if !self.sim.state(i).falling() {
                let ahead = self.sim.velocity(i).truncate().extend(0.0) * 0.22;
                let to = self.marble(i).at + ahead;
                let seat = &mut self.seats[i];
                seat.focus += (to - seat.focus) * (1.0 - (-6.0 * dt).exp());
            }
            let seat = &mut self.seats[i];
            seat.off *= (-FADE * dt).exp();
            seat.fall_age += dt;
            pass(&mut seat.word, dt);
        }
        for off in &mut self.things_off {
            *off *= (-FADE * dt).exp();
        }
        pass(&mut self.bout.shout, dt);
        for spark in &mut self.sparks {
            spark.age += dt;
        }
        self.sparks.retain(|s| s.age < SPARK);
    }
}

/// Lets a word stay `dt` longer, and takes it down when its time is up.
fn pass(word: &mut Option<Word>, dt: f32) {
    if let Some(w) = word {
        w.age += dt;
        if w.age >= w.life {
            *word = None;
        }
    }
}
