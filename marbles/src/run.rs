//! The session around the simulation: a `Seat` for each player. Alone, the first plays with this
//! device's own hands; in a party every seat is a phone's (`party` fills in `Seat::hand`), and a
//! test or the MCP server can hold any of them. It is pick a way to steer, play, finish, go again,
//! or gather in the lobby, where everyone can already roll about, and race. `record` keeps how it
//! all went.

use std::collections::VecDeque;

use gfg_drive::ticks::FixedTicks;
use glam::{Vec2, Vec3};

use crate::bench::{self, Cost};
use crate::course::MARBLE_R;
use crate::ghost::{Ghost, Trail};
use crate::gremlin::{Gremlin, REST};
use crate::hands::{Hands, Steer};
use crate::knockout::Bout;
use crate::mode::Mode;
use crate::night::Night;
use crate::picker::Board;
use crate::pitch::Contest;
use crate::record::{Record, Tally};
pub use crate::sim::HZ;
use crate::sim::{Command, Pose, Saved, Sim, WIND_UP};
use crate::teams::Clock;
use crate::turns::{Begin, Note};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Choose,
    /// A party gathering: phones join, and their marbles roll about at the start.
    Lobby,
    Play,
    Done,
}

/// How long a game waits for whoever is slow. Every device that runs it must know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hurry {
    /// For ever: they are in one room, and can say so.
    #[default]
    Never,
    /// A minute once the first is in.
    Friends,
    /// Half a minute, and four in all: a party night has more rounds.
    Night,
}

impl Hurry {
    /// In the order of their numbers in a message.
    pub const ALL: [Hurry; 3] = [Hurry::Never, Hurry::Friends, Hurry::Night];

    /// Ticks the rest have once the first is in, and a whole race has.
    fn within(self) -> (u32, u32) {
        match self {
            Hurry::Never => (u32::MAX, u32::MAX),
            Hurry::Friends => (HZ * 60, u32::MAX),
            Hurry::Night => (HZ * 30, HZ * 240),
        }
    }
}

/// The speed two marbles must meet at to throw sparks, m/s, and how many seconds those last.
pub(crate) const HARD: f32 = 2.2;
pub const SPARK: f32 = 0.7;

/// Where two marbles just met hard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spark {
    pub at: Vec3,
    pub speed: f32,
    pub age: f32,
}

/// What a button on the screen does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Steer this way, and start a run.
    Pick(Steer),
    Restart,
    Menu,
    Measure,
    /// Open the lobby for phones.
    Together,
    /// Start the party's race.
    Go,
    /// Play this instead.
    Mode(Mode),
    /// Open the board of every game, or shut it (`picker`).
    Games,
    /// Open the board of levels where the player has got to, or at one page of it.
    Levels,
    Page(usize),
    /// On to the level after this one.
    Next,
    /// Begin a party night.
    Night,
    /// Open a room for friends on their own screens.
    Friends,
    /// Hand on the invitation to it.
    Invite,
    /// Steer the next way, without starting anything.
    Steer,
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
    /// The fuse's beat: how near its end is, 0 to 1.
    Tick(f32),
    Checkpoint,
    Finish,
    /// A gremlin's bell.
    Bell,
}

/// How long a word stays, seconds, and one number of the count before a race.
pub(crate) const WORD: f32 = 1.4;
pub(crate) const COUNT: f32 = 0.75;
/// The lamps round a controller's dome.
pub const WIND_LAMPS: f32 = 12.0;

/// A word over the course.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Seconds it has been up, and will be.
    pub age: f32,
    pub life: f32,
}

impl Word {
    pub(crate) fn new(text: &str, life: f32) -> Option<Word> {
        Some(Word {
            text: text.to_string(),
            age: 0.0,
            life,
        })
    }
}

pub struct Session {
    pub stage: Stage,
    pub mode: Mode,
    pub bout: Bout,
    /// The party night this is a round of, if it is (`night`).
    pub night: Option<Night>,
    /// How much of the shaking a gremlin's bell gives the picture is still to come, 1 to 0.
    pub(crate) rung: f32,
    /// Counts the times play or a menu has begun, round and round: a phone's hand is for one.
    pub run: u8,
    pub sparks: Vec<Spark>,
    pub hands: Hands,
    pub sim: Sim,
    pub record: Record,
    /// The best run of the course being played, to race against (`ghost`).
    pub(crate) ghost: Ghost,
    pub cost: Option<Cost>,
    /// Seconds a frame has been taking lately, as this device really draws them.
    pub frame: f32,
    /// Whether the run just finished is this way's best yet.
    pub best_yet: bool,
    /// The players; in a party's lobby there may be none.
    pub seats: Vec<Seat>,
    /// Whether phones play, rather than this device's own hands.
    pub party: bool,
    /// Online, the colour of the player on this device; everyone else's hands come from theirs.
    pub online: Option<usize>,
    /// Whether friends' devices are told what happens here: this one is a game's host.
    pub told: bool,
    /// A bit for each colour whose hands come from a friend's device.
    pub remote: u8,
    /// Whether the player here came too late for this game, and looks on.
    pub watching: bool,
    pub(crate) hurry: Hurry,
    /// The tick the first was in at.
    pub(crate) first_in: Option<u32>,
    /// Everything a friend's device needs to run the same game, since it was last sent.
    pub(crate) notes: Vec<Note>,
    /// The seat of this device's own player.
    pub me: usize,
    /// What to show in place of the game while a friend's is not to be seen (`online`).
    pub notice: Option<(&'static str, &'static str)>,
    /// Whether there is a site to meet friends on.
    pub meets: bool,
    /// Whether they are on their way to a game with friends, and only have to pick how to steer.
    pub bound: bool,
    /// Whether the invitation has just been put where it can be pasted.
    pub sent: bool,
    /// Whether phones can join this screen: it is one people share, and has a site to join from.
    pub phones: bool,
    /// A camera to use in place of every seat's own, for looking at the art.
    pub eye: Option<gfg_scene::Camera>,
    /// Seconds this session has run, and this stage: what everything that sways goes by.
    pub seconds: f32,
    pub stage_age: f32,
    /// Seconds until a race may start: 0 for one player, who starts when they like.
    pub(crate) count: f32,
    /// Whether the picture is turned so a pitch runs up the screen: on this player's upright phone.
    pub turned: bool,
    /// The board that is up, if one is.
    pub picking: Option<Board>,
    pub(crate) ticks: FixedTicks,
    /// The course's toys one tick ago and now, and a pitch's ball or cores.
    pub(crate) toys: [Vec<Pose>; 2],
    pub(crate) things: [Vec<Pose>; 2],
    /// As a seat's `off`.
    pub(crate) things_off: Vec<Vec3>,
}

/// One player.
pub struct Seat {
    /// Their colour's number: a phone's seat, so it never changes under them.
    pub color: usize,
    /// Nobody's: `bot` steers it.
    pub bot: bool,
    /// The push as the screen shows it, and the button: read for every seat but the first.
    pub hand: (Vec2, bool),
    /// The marble one tick ago and now: the picture is drawn between them.
    pub(crate) marble: [Pose; 2],
    /// Where this player's camera looks.
    pub focus: Vec3,
    pub word: Option<Word>,
    /// Which came in it finished, from 0.
    pub place: Option<usize>,
    /// Seconds since it last fell off.
    pub fall_age: f32,
    /// Their phone is gone: the race does not wait for them.
    pub away: bool,
    /// What happened to them this frame, for their phone.
    pub hits: Vec<Hit>,
    /// Online, where the marble is drawn from where it is: a correction, fading (`friends`).
    pub(crate) off: Vec3,
    /// What a friend's device has sent for the ticks to come, and how many of those are used up.
    pub(crate) queue: VecDeque<(u8, Command)>,
    /// Ticks since they were heard.
    pub(crate) quiet: u32,
    pub(crate) last: Command,
    pub(crate) used: u8,
}

impl Seat {
    fn new(color: usize, at: Pose) -> Seat {
        Seat {
            color,
            bot: false,
            hand: (Vec2::ZERO, false),
            marble: [at; 2],
            focus: at.at,
            word: None,
            place: None,
            fall_age: 1e6,
            away: false,
            hits: Vec::new(),
            off: Vec3::ZERO,
            queue: VecDeque::new(),
            quiet: 0,
            last: Command::default(),
            used: 0,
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
            mode: Mode::default(),
            bout: Bout::default(),
            night: None,
            run: 0,
            sparks: Vec::new(),
            hands: Hands::new(Steer::Stick),
            record: Record::default(),
            ghost: Ghost::default(),
            cost: None,
            frame: 1.0 / 60.0,
            best_yet: false,
            seats: (0..sim.players())
                .map(|i| Seat::new(i, sim.marble(i)))
                .collect(),
            party: false,
            rung: 0.0,
            online: None,
            told: false,
            remote: 0,
            watching: false,
            hurry: Hurry::default(),
            first_in: None,
            notes: Vec::new(),
            me: 0,
            notice: None,
            meets: false,
            sent: false,
            bound: false,
            phones: false,
            eye: None,
            seconds: 0.0,
            stage_age: 0.0,
            count: 0.0,
            ticks: FixedTicks::new(1.0 / f64::from(HZ), 6),
            picking: None,
            turned: false,
            toys: [sim.toys(), sim.toys()],
            things: Default::default(),
            things_off: Vec::new(),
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
            Action::Menu => {
                self.night = None;
                self.party = false;
                self.online = None;
                self.follow_host();
                self.watching = false;
                self.hurry = Hurry::Never;
                self.notice = None;
                self.sent = false;
                self.bound = false;
                self.seat(&[0]);
                self.begin(Stage::Choose);
            }
            Action::Together => {
                self.night = None;
                self.party = true;
                self.told = true;
                self.remote = 0;
                self.seat(&[]);
                self.begin(Stage::Lobby);
            }
            Action::Go if self.is_many() && !self.seats.is_empty() => self.begin(Stage::Play),
            // `party` begins a night: it knows who is here.
            Action::Go | Action::Night | Action::Friends | Action::Invite => {}
            Action::Steer => {
                let at = Steer::ALL.iter().position(|s| *s == self.hands.steer);
                let next = at.map_or(0, |i| (i + 1) % Steer::ALL.len());
                self.hands.use_steer(Steer::ALL[next]);
            }
            Action::Mode(mode) => {
                self.night = None;
                self.mode = mode;
                self.begin(match self.is_many() {
                    true => Stage::Lobby,
                    false => Stage::Choose,
                });
            }
            Action::Games | Action::Levels | Action::Page(_) => {
                let on = self.record.next_level();
                self.picking = Board::after(self.picking, action, self.mode, on);
                self.stage_age = 0.0;
            }
            Action::Next => {
                if let Some(next) = self.mode.next_level().filter(|_| !self.seats.is_empty()) {
                    self.mode = next;
                    self.begin(Stage::Play);
                }
            }
            Action::Measure => self.cost = Some(bench::measure()),
        }
    }

    /// Everyone rolls about at the start until the game begins.
    pub(crate) fn wait_in_lobby(&mut self) {
        self.begin(Stage::Lobby);
    }

    /// Whether others play too, by phone or on their own screens.
    pub fn is_many(&self) -> bool {
        self.party || self.online.is_some()
    }

    pub(crate) fn begin(&mut self, stage: Stage) {
        self.stage = stage;
        self.picking = None;
        self.run = self.run.wrapping_add(1);
        self.stage_age = 0.0;
        self.count = 0.0;
        self.hands.let_go();
        self.ghost.now = Trail::default();
        // Nothing of the last game's match is left to this one.
        self.bout.shout = None;
        self.bout.clock = Clock::default();
        self.bout.over = None;
        self.bout.took = None;
        let people = self.seats.iter().filter(|s| !s.bot);
        let colors: Vec<usize> = people.map(|s| s.color).collect();
        self.first_in = None;
        if self.told {
            let night = self.night.as_ref().is_some_and(Night::is_on);
            self.hurry = match (night, self.remote) {
                (true, _) => Hurry::Night,
                (_, 0) => Hurry::Never,
                _ => Hurry::Friends,
            };
            self.watching = false;
            self.notes.push(Note::Begin(Begin {
                id: 0,
                stage,
                mode: self.mode,
                run: self.run,
                round: self.bout.round,
                hurry: self.hurry,
                colors: colors.clone(),
            }));
        }
        self.seat(&colors);
        self.toys = [self.sim.toys(), self.sim.toys()];
        if stage != Stage::Play {
            return;
        }
        match self.mode {
            Mode::Knockout | Mode::Fuse => self.start_match(),
            Mode::Team(contest) => self.start_contest(contest),
            Mode::Paint => self.start_painting(),
            Mode::Tether(_) => self.start_tied(),
            Mode::Big(_) => self.start_big(),
            _ if self.seats.len() > 1 => {
                self.count = 3.0 * COUNT;
                self.say_count();
            }
            _ => {}
        }
    }

    /// Puts new marbles at the start, one of each of these colours.
    pub(crate) fn seat(&mut self, colors: &[usize]) {
        self.sim = match (self.mode.course(), self.mode.pitch()) {
            (Some(_), _) if let Some(hill) = self.mode.hill() => Sim::climb(hill, colors.len()),
            (Some(course), _) if matches!(self.mode, Mode::Tether(_)) => {
                Sim::tied(course, colors.len())
            }
            (Some(course), _) => Sim::along(course, colors.len()),
            (_, Some(Contest::Paint)) => Sim::painting(colors.len()),
            (_, Some(contest)) => Sim::pitch(contest, colors.len()),
            _ => Sim::arena(colors.len(), None),
        };
        self.seats = (colors.iter().enumerate())
            .map(|(i, c)| Seat::new(*c, self.sim.marble(i)))
            .collect();
        let own = |c: &usize| Some(*c) == self.online;
        self.me = colors.iter().position(own).unwrap_or(0);
        self.things_off.clear();
    }

    /// Everyone's marble is where the simulation has just put it, with nothing in between.
    pub(crate) fn rest_marbles(&mut self) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.marble = [self.sim.marble(i); 2];
            seat.focus = seat.marble[1].at;
        }
        self.things = [self.sim.things(), self.sim.things()];
    }

    /// A match is won, and the arena stands still behind the result.
    pub(crate) fn is_over(&self) -> bool {
        !self.mode.is_race() && self.stage == Stage::Done
    }

    /// Whether one person plays, on this device or by phone.
    pub fn is_solo(&self) -> bool {
        self.seats.iter().filter(|s| !s.bot).count() == 1
    }

    /// Whether this screen is one player's own: alone, or with friends who have theirs.
    pub fn is_own(&self) -> bool {
        !self.watching && (self.is_solo() || self.online.is_some())
    }

    /// The seats of those who look at this screen when it is everyone's: all of them, but for
    /// friends who play along on their own.
    pub fn near(&self) -> Vec<usize> {
        let near = |i: &usize| self.remote >> self.seats[*i].color & 1 == 0;
        let near: Vec<usize> = (0..self.seats.len()).filter(near).collect();
        match near.is_empty() {
            true => (0..self.seats.len()).collect(),
            false => near,
        }
    }

    /// Whether everyone is on one picture, rather than each having their own.
    pub fn is_shared(&self) -> bool {
        !self.mode.is_race() || self.seats.len() <= 1
    }

    /// How the player alone here is doing, the way they steer.
    pub fn own_tally(&self) -> Tally {
        self.record.tally(self.mode, self.steering())
    }

    pub(crate) fn steering(&self) -> usize {
        if self.party {
            3
        } else {
            self.hands.steer as usize
        }
    }

    /// Who is in the lobby now, by colour. Those who were there roll on where they are.
    pub fn gather(&mut self, colors: &[usize]) {
        if self.stage != Stage::Lobby || self.seats.iter().map(|s| &s.color).eq(colors) {
            return;
        }
        let was: Vec<(usize, Vec3, Vec3)> = (self.seats.iter().enumerate())
            .filter(|(i, _)| !self.sim.state(*i).falling())
            .map(|(i, s)| (s.color, self.sim.marble(i).at, self.sim.velocity(i)))
            .collect();
        self.seat(colors);
        let mut stayed = Vec::new();
        for (color, at, velocity) in was {
            if let Some(who) = colors.iter().position(|c| *c == color) {
                self.place(who, at, velocity);
                stayed.push(who);
            }
        }
        // Whoever is new starts clear of those who rolled into their place.
        for who in (0..colors.len()).filter(|i| !stayed.contains(i)) {
            let clear = |at: &Vec3| {
                let mut others = (0..colors.len()).filter(|o| *o != who);
                others.all(|o| self.sim.marble(o).at.distance(*at) > 2.5 * MARBLE_R)
            };
            let own = self.sim.marble(who).at;
            let places = (0..12).map(|i| self.sim.start(i, 12));
            if let Some(at) = std::iter::once(own).chain(places).find(clear) {
                self.place(who, at, Vec3::ZERO);
            }
        }
    }

    /// Puts up the number the count has reached.
    pub(crate) fn say_count(&mut self) {
        let n = (self.count / COUNT).ceil() as u32;
        if n == 0 {
            self.sim.go();
        }
        let word = match n {
            0 => Word::new("GO!", 0.9),
            n => Word::new(&n.to_string(), COUNT),
        };
        for seat in &mut self.seats {
            seat.word.clone_from(&word);
        }
        if !self.mode.is_race() {
            self.bout.shout = word;
        }
    }

    pub fn tally(&self, steer: Steer) -> Tally {
        self.record.tally(self.mode, steer as usize)
    }

    /// A marble as it is now, between two ticks.
    pub fn marble(&self, who: usize) -> Pose {
        let [from, to] = self.seats[who].marble;
        let mut at = from.toward(to, self.ticks.alpha() as f32);
        at.at += self.seats[who].off;
        at
    }

    /// One of the course's toys, between two ticks.
    pub fn toy(&self, i: usize) -> Pose {
        let [from, to] = &self.toys;
        from[i].toward(to[i], self.ticks.alpha() as f32)
    }

    /// The big ball or a core, between two ticks; one put back somewhere has nothing between.
    pub fn thing(&self, i: usize) -> Pose {
        let [from, to] = &self.things;
        let off = self.things_off.get(i).copied().unwrap_or_default();
        let mut pose = match (from.get(i), to.get(i)) {
            (Some(a), Some(b)) if a.at.distance(b.at) < 1.0 => {
                a.toward(*b, self.ticks.alpha() as f32)
            }
            (_, Some(now)) => *now,
            _ => self.sim.things()[i],
        };
        pose.at += off;
        pose
    }

    /// The gremlin `who` has in hand: none once the round is won.
    pub fn gremlin(&self, who: usize) -> Option<&Gremlin> {
        let live = self.stage == Stage::Play && !self.bout.is_over();
        self.sim.gremlin(who).filter(|_| live)
    }

    /// How far a burst is wound up, 0 to 1.
    pub fn wound(&self, who: usize) -> f32 {
        // A gremlin's button fills up as it rests.
        if let Some(g) = self.gremlin(who) {
            return g.rested as f32 / REST as f32;
        }
        self.sim.state(who).wind as f32 / WIND_UP as f32
    }

    /// Goes back to a saved tick. False, with nothing changed, if it cannot be read.
    pub fn restore(&mut self, saved: &Saved) -> bool {
        if !self.sim.restore(saved) {
            return false;
        }
        self.count = 0.0;
        if !self.mode.is_race() && self.stage == Stage::Play {
            // Kept during the count, which is not kept: the floor must still fall.
            self.sim.go();
        }
        for seat in &mut self.seats {
            seat.word = None;
        }
        self.rest_marbles();
        self.toys = [self.sim.toys(), self.sim.toys()];
        true
    }

    /// Ends a race once everyone still here has finished.
    pub fn end_if_all_in(&mut self) {
        let waiting = |s: &Seat| s.place.is_none() && !s.away;
        let any = self.seats.iter().any(|s| s.place.is_some());
        if self.stage == Stage::Play && any && !self.seats.iter().any(waiting) {
            self.stage = Stage::Done;
            self.stage_age = 0.0;
        }
    }

    /// Ends a game that nobody plays any more, or a race that has waited long enough (`Hurry`). It
    /// goes by ticks alone, so that it ends on every device at once.
    pub(crate) fn hurry_in(&mut self) {
        if self.stage != Stage::Play || self.hurry == Hurry::Never {
            return;
        }
        let left_alone = self.seats.iter().filter(|s| !s.bot).all(|s| s.away);
        let mut late = false;
        if self.mode.is_race() {
            let (within, longest) = self.hurry.within();
            let now = self.sim.tick;
            if self.first_in.is_none() && self.seats.iter().any(|s| s.place.is_some()) {
                self.first_in = Some(now);
            }
            let left = self.first_in.map(|t| (t + within).saturating_sub(now));
            late = left == Some(0) || now > longest;
            let word = match left {
                Some(l) if l == 10 * HZ => Word::new("10 SECONDS", 1.6),
                Some(l) if l > 0 && l <= 3 * HZ && l % HZ == 0 => {
                    Word::new(&(l / HZ).to_string(), 0.9)
                }
                _ => None,
            };
            if word.is_some() {
                for seat in self.seats.iter_mut().filter(|s| s.place.is_none()) {
                    seat.word.clone_from(&word);
                }
            }
        }
        if left_alone || late {
            self.stage = Stage::Done;
            self.stage_age = 0.0;
        }
    }

    /// Puts a marble somewhere, rolling at `velocity`: for looking at one spot.
    pub fn place(&mut self, who: usize, at: Vec3, velocity: Vec3) {
        self.sim.place(who, at, velocity);
        self.seats[who].marble = [self.sim.marble(who); 2];
        self.seats[who].focus = at;
    }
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
    fn a_marble_put_back_finds_the_phone_level_however_it_is_held() {
        let mut s = Session::new();
        let size = Vec2::new(390.0, 780.0);
        let hold = |s: &mut Session, lean: (f64, f64)| {
            s.advance(1.0 / 60.0, &[], Some(lean), size);
            s.seats[0].hand.0
        };
        s.act(Action::Pick(Steer::Tilt));
        assert_eq!(hold(&mut s, (0.0, 40.0)), Vec2::ZERO);
        assert!(hold(&mut s, (12.0, 30.0)).length() > 0.5);
        // Off the edge, still leaning.
        s.place(0, Vec3::new(13.0, 5.0, 6.0), Vec3::ZERO);
        let mut ticks = 0;
        while s.sim.state(0).falls == 0 || s.sim.state(0).falling() {
            hold(&mut s, (12.0, 30.0));
            ticks += 1;
            assert!(ticks < 300, "it never came back");
        }
        assert_eq!(hold(&mut s, (12.0, 30.0)), Vec2::ZERO);
        // And leaning from there steers.
        assert!(hold(&mut s, (0.0, 30.0)).x < -0.5);
    }

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(time(0), "0.00");
        assert_eq!(time(1234), "20.56");
        assert_eq!(time(3750), "1:02.50");
    }
}
