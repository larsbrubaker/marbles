//! The session around the simulation: a `Seat` for each player, of whom the first plays with this
//! device's own hands and the rest are told what to do (`Seat::hand`: a phone's messages later, a
//! test's or the MCP server's now). It is pick a way to steer, play, finish, go again. It keeps what
//! tells the ways of steering apart (`Tally`: how often each was picked, finished, and its
//! best time) for as long as the page is open.

use gfg_drive::ticks::FixedTicks;
use glam::{Vec2, Vec3};

use crate::bench::{self, Cost};
use crate::hands::{Finger, Hands, Steer};
use crate::look;
use crate::sim::{Command, Event, Pose, Saved, Sim, HZ, WIND_UP};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Choose,
    Play,
    Done,
}

/// What a button on the screen does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Steer this way, and start a run.
    Pick(Steer),
    Restart,
    Menu,
    Measure,
}

/// How one way of steering has done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Runs begun with a push; a run left at the start line does not count.
    pub runs: u32,
    pub finishes: u32,
    /// Ticks.
    pub best: Option<u32>,
}

/// What should be heard this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    /// How fast the marble is rolling on the ground, 0 to 1.
    pub roll: f32,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// How hard, 0 to 1.
    Knock(f32),
    Burst(f32),
    Fell,
    Checkpoint,
    Finish,
}

/// How long a word stays, seconds, and one number of the count before a race.
const WORD: f32 = 1.4;
const COUNT: f32 = 0.75;

/// A word over the course.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Seconds it has been up, and will be.
    pub age: f32,
    pub life: f32,
}

impl Word {
    fn new(text: &str, life: f32) -> Option<Word> {
        Some(Word {
            text: text.to_string(),
            age: 0.0,
            life,
        })
    }
}

pub struct Session {
    pub stage: Stage,
    pub hands: Hands,
    pub sim: Sim,
    pub tally: [Tally; 3],
    pub cost: Option<Cost>,
    /// Seconds a frame has been taking lately, as this device really draws them.
    pub frame: f32,
    /// Whether the run just finished is this way's best yet.
    pub best_yet: bool,
    pub seats: Vec<Seat>,
    /// A camera to use in place of every seat's own, for looking at the art.
    pub eye: Option<gfg_scene::Camera>,
    /// Seconds this session has run, and this stage: what everything that sways goes by.
    pub seconds: f32,
    pub stage_age: f32,
    /// Seconds until a race may start: 0 for one player, who starts when they like.
    count: f32,
    ticks: FixedTicks,
    hammer: [Pose; 2],
}

/// One player.
pub struct Seat {
    /// The push as the screen shows it, and the button: read for every seat but the first.
    pub hand: (Vec2, bool),
    /// The marble one tick ago and now: the picture is drawn between them.
    marble: [Pose; 2],
    /// Where this player's camera looks.
    pub focus: Vec3,
    pub word: Option<Word>,
    /// Which came in it finished, from 0.
    pub place: Option<usize>,
    /// Seconds since it last fell off.
    pub fall_age: f32,
}

impl Seat {
    fn new(at: Pose) -> Seat {
        Seat {
            hand: (Vec2::ZERO, false),
            marble: [at; 2],
            focus: at.at,
            word: None,
            place: None,
            fall_age: 1e6,
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

impl Session {
    pub fn new() -> Session {
        Session::with(1)
    }

    /// A game for `players`.
    pub fn with(players: usize) -> Session {
        let sim = Sim::with(players);
        Session {
            stage: Stage::Choose,
            hands: Hands::new(Steer::Stick),
            tally: [Tally::default(); 3],
            cost: None,
            frame: 1.0 / 60.0,
            best_yet: false,
            seats: seats(&sim),
            eye: None,
            seconds: 0.0,
            stage_age: 0.0,
            count: 0.0,
            ticks: FixedTicks::new(1.0 / f64::from(HZ), 6),
            hammer: [sim.hammer(); 2],
            sim,
        }
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Pick(steer) => {
                self.hands.use_steer(steer);
                self.begin(Stage::Play);
            }
            Action::Restart => self.begin(Stage::Play),
            Action::Menu => self.begin(Stage::Choose),
            Action::Measure => self.cost = Some(bench::measure()),
        }
    }

    fn begin(&mut self, stage: Stage) {
        self.stage = stage;
        self.stage_age = 0.0;
        self.count = 0.0;
        self.hands.let_go();
        self.sim = Sim::with(self.seats.len());
        self.seats = seats(&self.sim);
        self.hammer = [self.sim.hammer(); 2];
        if stage == Stage::Play && self.seats.len() > 1 {
            self.count = 3.0 * COUNT;
            self.say_count();
        }
    }

    /// Puts up the number the count has reached.
    fn say_count(&mut self) {
        let n = (self.count / COUNT).ceil() as u32;
        for seat in &mut self.seats {
            seat.word = match n {
                0 => Word::new("GO!", 0.9),
                n => Word::new(&n.to_string(), COUNT),
            };
        }
    }

    pub fn tally(&self, steer: Steer) -> &Tally {
        &self.tally[steer as usize]
    }

    /// A marble as it is now, between two ticks.
    pub fn marble(&self, who: usize) -> Pose {
        let [from, to] = self.seats[who].marble;
        from.toward(to, self.ticks.alpha() as f32)
    }

    pub fn hammer(&self) -> Pose {
        self.hammer[0].toward(self.hammer[1], self.ticks.alpha() as f32)
    }

    /// How far a burst is wound up, 0 to 1.
    pub fn wound(&self, who: usize) -> f32 {
        self.sim.state(who).wind as f32 / WIND_UP as f32
    }

    /// Runs on by a frame of `dt` seconds and says what should be heard.
    pub fn advance(
        &mut self,
        dt: f32,
        fingers: &[Finger],
        tilt: Option<(f64, f64)>,
        size: Vec2,
    ) -> Sound {
        // A tab back from the background does not play the time it missed.
        self.frame += (dt.min(1.0) - self.frame) * 0.05;
        let dt = dt.clamp(0.0, 0.1);
        self.seats[0].hand = self.hands.read(fingers, tilt, size, dt);
        let mut sound = Sound::default();
        for _ in 0..self.ticks.advance(f64::from(dt)) {
            self.tick(&mut sound);
        }
        self.look_on(dt, &mut sound);
        sound
    }

    /// Runs exactly one tick with every seat's `hand` as it stands, the first's included: how a
    /// test or a tool plays, a frame at a time.
    pub fn step(&mut self) -> Sound {
        let mut sound = Sound::default();
        self.tick(&mut sound);
        // The picture is this tick's own, not one between two.
        for seat in &mut self.seats {
            seat.marble[0] = seat.marble[1];
        }
        self.hammer[0] = self.hammer[1];
        self.look_on(1.0 / HZ as f32, &mut sound);
        sound
    }

    /// Goes back to a saved tick. False, with nothing changed, if it cannot be read.
    pub fn restore(&mut self, saved: &Saved) -> bool {
        if !self.sim.restore(saved) {
            return false;
        }
        self.count = 0.0;
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.word = None;
            seat.marble = [self.sim.marble(i); 2];
            seat.focus = seat.marble[1].at;
        }
        self.hammer = [self.sim.hammer(); 2];
        true
    }

    /// Puts a marble somewhere, rolling at `velocity`: for looking at one spot.
    pub fn place(&mut self, who: usize, at: Vec3, velocity: Vec3) {
        self.sim.place(who, at, velocity);
        self.seats[who].marble = [self.sim.marble(who); 2];
        self.seats[who].focus = at;
    }

    fn tick(&mut self, sound: &mut Sound) {
        let playing = self.stage != Stage::Choose && self.count <= 0.0;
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
        let commands: Vec<Command> = self
            .seats
            .iter()
            .map(|s| match playing {
                true => Command::new(look::to_world(s.hand.0), s.hand.1),
                false => Command::default(),
            })
            .collect();
        let waiting = self.sim.state(0).started.is_none();
        self.sim.step(&commands);
        if waiting && self.sim.state(0).started.is_some() {
            self.tally[self.hands.steer as usize].runs += 1;
        }
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.marble = [seat.marble[1], self.sim.marble(i)];
        }
        self.hammer = [self.hammer[1], self.sim.hammer()];
        for (who, event) in self.sim.take_events() {
            self.on_event(who, event, sound);
        }
    }

    /// The cameras and the words, `dt` seconds on.
    fn look_on(&mut self, dt: f32, sound: &mut Sound) {
        self.seconds += dt;
        self.stage_age += dt;
        let state = self.sim.state(0);
        if state.grounded && !state.falling() {
            sound.roll = (self.sim.velocity(0).length() / 9.0).min(1.0);
        }
        for i in 0..self.seats.len() {
            // Off the edge, the camera watches the marble go rather than going with it.
            if !self.sim.state(i).falling() {
                let ahead = self.sim.velocity(i).truncate().extend(0.0) * 0.22;
                let to = self.marble(i).at + ahead;
                let seat = &mut self.seats[i];
                seat.focus += (to - seat.focus) * (1.0 - (-6.0 * dt).exp());
            }
            let seat = &mut self.seats[i];
            seat.fall_age += dt;
            if let Some(word) = &mut seat.word {
                word.age += dt;
                if word.age >= word.life {
                    seat.word = None;
                }
            }
        }
    }

    fn on_event(&mut self, who: usize, event: Event, sound: &mut Sound) {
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
            }
            Event::Checkpoint(_) => {
                sound.hits.push(Hit::Checkpoint);
                self.seats[who].word = Word::new("CHECKPOINT", WORD);
            }
            Event::Finish => {
                sound.hits.push(Hit::Finish);
                let place = self.seats.iter().filter(|s| s.place.is_some()).count();
                self.seats[who].place = Some(place);
                if self.seats.len() > 1 {
                    self.seats[who].word = Word::new("FINISH!", 1.6);
                    if place + 1 == self.seats.len() {
                        self.stage = Stage::Done;
                        self.stage_age = 0.0;
                    }
                    return;
                }
                let time = self.sim.state(0).clock();
                let t = &mut self.tally[self.hands.steer as usize];
                t.finishes += 1;
                self.best_yet = t.best.is_none_or(|b| time < b);
                if self.best_yet {
                    t.best = Some(time);
                }
                self.stage = Stage::Done;
                self.stage_age = 0.0;
                self.seats[0].word = None;
            }
        }
    }
}

fn seats(sim: &Sim) -> Vec<Seat> {
    (0..sim.players())
        .map(|i| Seat::new(sim.marble(i)))
        .collect()
}

/// Ticks as a time: `12.34` or `1:02.34`.
pub fn time(ticks: u32) -> String {
    let hundredths = ticks * 100 / HZ;
    let (m, s) = (hundredths / 6000, hundredths % 6000);
    if m == 0 {
        format!("{}.{:02}", s / 100, s % 100)
    } else {
        format!("{m}:{:02}.{:02}", s / 100, s % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_counts_once_it_is_pushed() {
        let size = Vec2::new(800.0, 400.0);
        let mut s = Session::new();
        s.act(Action::Pick(Steer::Stick));
        for _ in 0..10 {
            s.advance(1.0 / 60.0, &[], None, size);
        }
        assert_eq!(s.tally(Steer::Stick).runs, 0);
        assert_eq!(s.sim.state(0).clock(), 0);
        s.hands.key(&agg_gui::event::Key::ArrowUp, true);
        for _ in 0..30 {
            s.advance(1.0 / 60.0, &[], None, size);
            assert_eq!(s.wound(0), 0.0, "steering alone never winds up a burst");
        }
        assert_eq!(s.tally(Steer::Stick).runs, 1);
        assert_eq!(s.tally(Steer::Swipe).runs, 0);
        // Up the screen is away from the camera: +x and +y alike.
        let v = s.sim.velocity(0);
        assert!(v.x > 1.0 && (v.x - v.y).abs() < 0.05, "{v}");
    }

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(time(0), "0.00");
        assert_eq!(time(1234), "20.56");
        assert_eq!(time(3750), "1:02.50");
    }
}
