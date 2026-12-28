//! Friends each on their own screen: what gfg-net asks of a game, as the session does it. The room,
//! the messages, running ahead and going on without the host are gfg-net's; here is what every
//! device must know to run the same marbles, how a picture that was wrong slides right, and what a
//! friend may ask for.

use gfg_net::words::{Begin, Turn};
use gfg_net::{Game, Hand, Phase, Player, Role, Say, MOST};
use glam::Vec3;

use crate::mode::Mode;
use crate::night::{Night, Part};
use crate::run::{Action, Hurry, Session, Sound, Stage, HZ};
use crate::sim::Command;
use crate::wire::ToGame;

/// A correction of more than this many metres is a jump: nobody can have rolled there.
const JUMP: f32 = 1.5;

impl Hand for Command {
    fn parts(self) -> ([i8; 2], bool) {
        (self.push, self.button)
    }
    fn of(push: [i8; 2], button: bool) -> Command {
        Command { push, button }
    }
}

/// How a game, or its lobby, begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub stage: Stage,
    pub mode: Mode,
    pub round: u32,
    pub hurry: Hurry,
    /// Whether whoever is left behind is brought up (`pack`).
    pub pack: bool,
}

impl Say for Start {
    fn write(&self, out: &mut Vec<u8>) {
        let on = u8::from(self.stage != Stage::Lobby);
        out.push(on | (self.hurry as u8) << 1 | u8::from(self.pack) << 3);
        out.extend((self.mode.number() as u16).to_le_bytes());
        out.extend(self.round.to_le_bytes());
    }
    fn read(bytes: &[u8]) -> Option<Start> {
        let [stage, m0, m1, r0, r1, r2, r3] = *bytes else {
            return None;
        };
        Some(Start {
            stage: match stage & 1 {
                0 => Stage::Lobby,
                _ => Stage::Play,
            },
            mode: Mode::of(usize::from(u16::from_le_bytes([m0, m1])))?,
            round: u32::from_le_bytes([r0, r1, r2, r3]),
            hurry: Hurry::ALL.get(usize::from(stage >> 1 & 3)).copied()?,
            pack: stage >> 3 & 1 == 1,
        })
    }
}

/// Would you press this for everyone: `Go`, `Next`, `Night` or a `Mode`.
impl Say for Action {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Action::Mode(mode) => {
                out.push(2);
                out.extend((mode.number() as u16).to_le_bytes());
            }
            Action::Next => out.push(1),
            Action::Night => out.push(3),
            _ => out.push(0),
        }
    }
    fn read(bytes: &[u8]) -> Option<Action> {
        match *bytes {
            [0] => Some(Action::Go),
            [1] => Some(Action::Next),
            [3] => Some(Action::Night),
            [2, low, high] => {
                Mode::of(usize::from(u16::from_le_bytes([low, high]))).map(Action::Mode)
            }
            _ => None,
        }
    }
}

impl Say for Night {
    fn write(&self, out: &mut Vec<u8>) {
        night_bytes(self, out);
    }
    fn read(bytes: &[u8]) -> Option<Night> {
        read_night(bytes)
    }
}

fn color(byte: u8) -> Option<usize> {
    (usize::from(byte) < MOST).then_some(byte.into())
}

/// A party night in one message: whose turn it is and what for, what was played, and everyone's
/// points. A night's games are all among the first of `Mode::ALL`.
fn night_bytes(night: &Night, out: &mut Vec<u8>) {
    let (part, who, offer) = match night.part {
        Part::Card => (0, 0, [0; 3]),
        Part::Round => (1, 0, [0; 3]),
        Part::Pick(who, offer) => (2, who as u8, offer.map(|m| m.number() as u8)),
        Part::Over => (3, 0, [0; 3]),
    };
    out.extend([part, who, offer[0], offer[1], offer[2]]);
    out.push((night.age * 10.0).clamp(0.0, 255.0) as u8);
    out.extend(night.seed().to_le_bytes());
    out.push(night.played.len() as u8);
    out.extend(night.played.iter().map(|m| m.number() as u8));
    for ((color, points), gained) in night.points.iter().zip(&night.gained) {
        out.extend([*color as u8, *points as u8, *gained as u8]);
    }
}

fn read_night(bytes: &[u8]) -> Option<Night> {
    let [part, who, a, b, c, age, rest @ ..] = bytes else {
        return None;
    };
    let (seed, rest) = rest.split_first_chunk::<8>()?;
    let (many, rest) = rest.split_first()?;
    let (played, points) = rest.split_at_checked(usize::from(*many))?;
    let mode = |n: &u8| Mode::of(usize::from(*n));
    let part = match part {
        0 => Part::Card,
        1 => Part::Round,
        2 => Part::Pick(color(*who)?, [mode(a)?, mode(b)?, mode(c)?]),
        3 => Part::Over,
        _ => return None,
    };
    let (each, over) = points.as_chunks::<3>();
    if played.is_empty() || !over.is_empty() || each.len() > 8 {
        return None;
    }
    let played = played.iter().map(mode).collect::<Option<Vec<_>>>()?;
    let colors = each.iter().map(|p| Some((color(p[0])?, u32::from(p[1]))));
    let points = colors.collect::<Option<Vec<_>>>()?;
    let gained = each.iter().map(|p| u32::from(p[2])).collect();
    let age = f32::from(*age) / 10.0;
    Some(Night::told(
        played,
        points,
        gained,
        part,
        age,
        u64::from_le_bytes(*seed),
    ))
}

impl Game for Session {
    type Hand = Command;
    type Start = Start;
    type Ask = Action;
    /// How the party night stands, if there is one.
    type News = Night;
    type Sound = Sound;

    fn build() -> u32 {
        gfg_stamp::read(env!("MARBLES_BUILD"))
    }

    fn role(&self) -> &Role<Command, Start> {
        &self.net
    }

    fn role_mut(&mut self) -> &mut Role<Command, Start> {
        &mut self.net
    }

    fn run(&self) -> u8 {
        self.run
    }

    fn phase(&self) -> Phase {
        match self.stage {
            Stage::Lobby => Phase::Lobby,
            Stage::Play => Phase::Play,
            Stage::Choose | Stage::Done => Phase::Done,
        }
    }

    fn is_over(&self) -> bool {
        Session::is_over(self)
    }

    fn players(&self) -> Vec<Player> {
        let people = self.seats.iter().filter(|s| !s.bot);
        let player = |s: &crate::run::Seat| Player {
            color: s.color,
            away: s.away,
        };
        people.map(player).collect()
    }

    fn set_away(&mut self, color: usize, away: bool) {
        let mut people = self.seats.iter_mut().filter(|s| !s.bot);
        if let Some(seat) = people.find(|s| s.color == color) {
            seat.away = away;
        }
    }

    fn begin(&mut self, begin: &Begin<Start>) {
        self.mode = begin.start.mode;
        self.run = begin.run.wrapping_sub(1);
        self.bout.round = begin.start.round;
        self.seat(&begin.colors);
        Session::begin(self, begin.start.stage);
        self.hurry = begin.start.hurry;
        if begin.start.pack {
            self.sim.keep_together();
        }
    }

    fn play(&mut self, turn: &Turn<Command>, sound: &mut Sound) {
        self.show(turn, sound);
        self.look_on(1.0 / HZ as f32, sound);
    }

    fn sum(&self) -> Option<u32> {
        let due = self.sim.tick.is_multiple_of(HZ);
        due.then(|| self.sim.hash() as u32)
    }

    fn own(&self) -> Command {
        let own = self.seats.get(self.me);
        let own = own.map_or(Default::default(), |s| s.hand);
        Command::new(self.way(own.0), own.1)
    }

    /// Runs the marbles, and nothing of the rules, on by a tick.
    fn guess(&mut self, said: &[Command], own: Command) {
        self.foresee(said, own);
        self.moved();
    }

    // What was drawn somewhere else slides over.
    fn follow(&mut self, truth: &Session, said: &[Command], since: &[Command]) {
        if truth.bout.round != self.bout.round {
            self.hands.level();
        }
        if truth.stage != self.stage {
            self.stage = truth.stage;
            self.stage_age = 0.0;
        }
        self.bout.clone_from(&truth.bout);
        self.count = truth.count;
        self.sparks.clone_from(&truth.sparks);
        for (seat, from) in self.seats.iter_mut().zip(&truth.seats) {
            seat.word.clone_from(&from.word);
            seat.place = from.place;
            seat.away = from.away;
            seat.fall_age = from.fall_age;
        }
        self.rung = self.rung.max(truth.rung);
        if !self.sim.restore(&truth.sim.save()) {
            return;
        }
        for own in since {
            self.foresee(said, *own);
        }
        for i in 0..self.seats.len() {
            let now = self.sim.marble(i);
            let seat = &mut self.seats[i];
            let by = now.at - seat.marble[1].at;
            slide(&mut seat.off, by);
            seat.marble[0].at += by;
            seat.marble[1] = now;
        }
        let now = self.sim.things();
        self.things_off.resize(now.len(), Vec3::ZERO);
        for ((off, was), now) in self.things_off.iter_mut().zip(&self.things[1]).zip(&now) {
            slide(off, now.at - was.at);
        }
        self.things = [now.clone(), now];
        self.toys[1] = self.sim.toys();
    }
    /// Only the picture's: the cameras go on by the frame.
    fn show(&mut self, turn: &Turn<Command>, sound: &mut Sound) {
        for (i, seat) in self.seats.iter_mut().enumerate().take(MOST) {
            seat.away = turn.away >> i & 1 == 1;
        }
        self.run_tick(&turn.said, sound);
    }

    /// Someone with no marble in the game looks at whoever is out in front.
    fn look_on(&mut self) {
        let racing = |i: &usize| !self.seats[*i].away && self.seats[*i].place.is_none();
        let first = (0..self.seats.len()).filter(racing);
        let far = |i: &usize| (self.sim.state(*i).checkpoint, usize::MAX - i);
        self.me = first.max_by_key(far).unwrap_or(self.me);
    }

    fn hush(sound: &mut Sound) {
        sound.hits.truncate(8);
    }

    fn adopt(&mut self, mut game: Session) {
        // The game as it was told has no picture: that goes on from this device's own.
        self.follow(&game, &[], &[]);
        for (new, old) in game.seats.iter_mut().zip(&self.seats) {
            (new.marble, new.off, new.focus) = (old.marble, old.off, old.focus);
        }
        game.toys = std::mem::take(&mut self.toys);
        game.things = std::mem::take(&mut self.things);
        game.things_off = std::mem::take(&mut self.things_off);
        std::mem::swap(&mut game.hands, &mut self.hands);
        std::mem::swap(&mut game.record, &mut self.record);
        std::mem::swap(&mut game.ghost, &mut self.ghost);
        std::mem::swap(&mut game.ticks, &mut self.ticks);
        game.night = self.night.take();
        game.cost = self.cost.take();
        game.eye = self.eye.take();
        *self = Session {
            frame: self.frame,
            seconds: self.seconds,
            me: self.me,
            meets: self.meets,
            phones: self.phones,
            sent: self.sent,
            music: self.music,
            turned: self.turned,
            net: std::mem::take(&mut self.net),
            ..game
        };
    }

    fn lobby(&mut self, colors: &[usize]) {
        // Whoever is choosing a game meanwhile goes on choosing.
        let picking = self.picking;
        self.seat(colors);
        self.wait_in_lobby();
        self.picking = picking;
    }

    fn gather(&mut self, colors: &[usize]) {
        Session::gather(self, colors);
    }

    fn frame(&mut self) {
        for seat in &mut self.seats {
            seat.hits.clear();
        }
    }

    fn tick(&mut self, sound: &mut Sound) {
        Session::tick(self, sound);
    }

    fn between(&mut self, seconds: f32, here: &[usize]) {
        self.night_on(seconds, here);
    }

    fn ask(&mut self, color: usize, ask: &Action, here: &[usize], now: f64) {
        // While a night is on, what comes next is not for just anyone to say.
        if self.night.as_ref().is_some_and(Night::is_on) {
            if let Action::Mode(mode) = ask {
                self.pick_round(color, *mode, here);
            }
            return;
        }
        match ask {
            Action::Mode(_) => self.act(*ask),
            Action::Night => self.start_night(here, now.to_bits()),
            Action::Go | Action::Restart => {
                self.night = None;
                self.seat(here);
                self.act(Action::Go);
            }
            Action::Next => {
                if let Some(next) = self.mode.next_level() {
                    self.mode = next;
                    self.ask(color, &Action::Go, here, now);
                }
            }
            _ => {}
        }
    }

    fn news(&self) -> Option<Night> {
        self.night.clone()
    }

    fn set_news(&mut self, news: Option<Night>) {
        self.night = news;
    }

    fn is_old_news(was: &Option<Night>, is: &Option<Night>) -> bool {
        // How long a part of it has lasted goes on by itself on every device.
        let but_age = |night: &Option<Night>| {
            let mut night = night.clone();
            if let Some(n) = &mut night {
                n.age = 0.0;
            }
            night
        };
        but_age(was) == but_age(is)
    }

    fn wait(&mut self, seconds: f32) {
        if let Some(night) = &mut self.night {
            night.age += seconds;
        }
    }

    fn is_controller(bytes: &[u8]) -> bool {
        ToGame::read(bytes).is_some()
    }
}

impl Session {
    fn foresee(&mut self, said: &[Command], own: Command) {
        if self.is_over() {
            return;
        }
        let mut said = said.to_vec();
        if let Some(c) = said.get_mut(self.me) {
            *c = own;
        }
        let commands = self.commands(&said);
        self.sim.step(&commands);
        self.sim.take_events();
    }
}

/// Something is `by` from where it was thought to be: it is drawn there still, for now.
fn slide(off: &mut Vec3, by: Vec3) {
    *off -= by;
    if off.length() > JUMP {
        *off = Vec3::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gfg_net::words::FIRST;

    fn bytes(what: &impl Say) -> Vec<u8> {
        let mut out = Vec::new();
        what.write(&mut out);
        // With what gfg-net puts before it, and eight colours.
        assert!(out.len() + 14 <= gfg_pad::frame::MOST_TO_PAD, "{what:?}");
        out
    }

    #[test]
    fn everything_reads_back_and_fits_the_relay() {
        // As long as one gets: eight players, after the last round.
        let mut night = Night::new(&[0, 1, 2, 3, 4, 5, 6, 7], 1 << 60);
        night.played = Mode::ALL[..5].to_vec();
        night.points = (0..8).map(|c| (c, 48)).collect();
        let mut picking = night.clone();
        picking.part = Part::Pick(7, [Mode::Fuse, Mode::Paint, Mode::Knockout]);
        for n in [night, picking] {
            assert_eq!(Night::read(&bytes(&n)), Some(n));
        }
        for hurry in Hurry::ALL {
            let start = Start {
                stage: Stage::Play,
                mode: Mode::Big(2),
                round: 70_000,
                hurry,
                pack: true,
            };
            assert_eq!(Start::read(&bytes(&start)), Some(start));
        }
        let level = Action::Mode(Mode::Level(39));
        for ask in [Action::Go, Action::Next, Action::Night, level] {
            assert_eq!(Action::read(&bytes(&ask)), Some(ask));
        }
        let hand = Command {
            push: [-127, 3],
            button: true,
        };
        assert_eq!(Command::of(hand.parts().0, hand.parts().1), hand);
    }

    #[test]
    fn nonsense_is_nothing_and_a_controller_is_not_a_friend() {
        assert_eq!(Start::read(&[1, 255, 255, 0, 0, 0, 0]), None);
        assert_eq!(Start::read(&[7, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(Action::read(&[9]), None);
        assert_eq!(Night::read(&[]), None);
        for first in FIRST..=255 {
            assert_eq!(ToGame::read(&[first, 0, 0, 1, 2, 0]), None);
        }
    }
}
