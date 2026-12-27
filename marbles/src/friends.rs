//! A game with friends, each on their own screen. One device is the host: its `Session` is the
//! game, and it tells the others (`turns`) which game begins and what every player's hands said in
//! every tick. A friend's device runs the same ticks from that, a moment late (`Friend::truth`),
//! and shows a copy of it run on ahead with what this player's own hands have said since: so their
//! marble answers at once, and is put right gently when the others turn out to have done
//! something else. Nobody waits for a slow connection: a player who is not heard goes on as they
//! were.
//!
//! Here is what happens at both ends; how the messages travel is `online`.

use std::collections::VecDeque;

use glam::Vec3;

use crate::run::{Seat, Session, Sound, Stage, HZ};
use crate::sim::Command;
use crate::turns::{HandsSaid, Note, ToFriend, Turn, HANDS_EACH, TICKS_EACH};

/// How many can play: the host and one for each other colour.
pub const MOST: usize = 8;
/// What a friend has sent may pile up by this much when it comes in bursts. More is skipped, or
/// they would play that far behind.
const PILE: usize = 6;
/// How far a friend's device runs ahead of the host with nothing heard: then it stops and waits.
const AHEAD: usize = 45;
/// A correction longer than this is a jump, not a slide.
const JUMP: f32 = 1.5;

impl Seat {
    /// What a friend's hands say this tick.
    pub(crate) fn take(&mut self) -> Command {
        if self.away {
            self.queue.clear();
            self.last = Command::default();
            return self.last;
        }
        while self.queue.len() > PILE {
            self.queue.pop_front();
            self.used = self.used.wrapping_add(1);
        }
        if let Some(next) = self.queue.pop_front() {
            self.last = next;
            self.used = self.used.wrapping_add(1);
        }
        self.last
    }
}

/// The host's end: a friend's colour is their seat in the room and one, the host's own being 0.
#[derive(Default)]
pub struct Hosting {
    /// Who is in the room, by colour, and who of them has all of the game now on.
    here: [bool; MOST],
    along: [bool; MOST],
    batch: Vec<(Turn, Vec<u8>)>,
    out: Vec<(usize, ToFriend)>,
}

impl Hosting {
    /// A friend is here, or back.
    pub fn came(&mut self, color: usize) {
        if color >= MOST {
            return self.out.push((color, ToFriend::Full));
        }
        self.here[color] = true;
        self.along[color] = false;
        self.out.push((color, ToFriend::Hello(color)));
    }

    pub fn went(&mut self, color: usize) {
        if color < MOST {
            self.here[color] = false;
            self.along[color] = false;
        }
    }

    /// Takes in what a friend's hands said.
    pub fn heard(&mut self, session: &mut Session, color: usize, hands: &HandsSaid) {
        let run = session.run;
        let seat = session
            .seats
            .iter_mut()
            .find(|s| s.color == color && !s.bot);
        if let Some(seat) = seat.filter(|_| hands.run == run && self.along(color)) {
            seat.queue.extend(&hands.said);
        }
    }

    fn along(&self, color: usize) -> bool {
        self.along.get(color) == Some(&true)
    }

    /// Everyone who could play now, the host first.
    pub fn colors(&self) -> Vec<usize> {
        (0..MOST).filter(|c| *c == 0 || self.here[*c]).collect()
    }

    /// Before a frame's ticks: a lobby begins anew when someone comes or goes, and a game does not
    /// wait for whoever has gone.
    pub fn gather(&mut self, session: &mut Session) {
        let colors = self.colors();
        let news = !session.seats.iter().map(|s| &s.color).eq(&colors)
            || colors.iter().any(|c| *c != 0 && !self.along[*c]);
        if session.stage == Stage::Lobby && news {
            session.seat(&colors);
            session.wait_in_lobby();
            // Whoever is new is told when this is sent; nobody is new twice.
            self.pack(session);
        }
        for seat in session.seats.iter_mut().filter(|s| !s.bot) {
            seat.away = seat.color != 0 && !self.along[seat.color];
        }
    }

    /// After a frame's ticks: what to send, and to which colour.
    pub fn tell(&mut self, session: &mut Session) -> Vec<(usize, ToFriend)> {
        self.pack(session);
        std::mem::take(&mut self.out)
    }

    fn pack(&mut self, session: &mut Session) {
        for note in std::mem::take(&mut session.notes) {
            match note {
                Note::Begin {
                    stage,
                    mode,
                    run,
                    round,
                    colors,
                } => {
                    self.flush(session);
                    self.along = std::array::from_fn(|c| self.here[c] && colors.contains(&c));
                    let begin = ToFriend::Begin {
                        stage,
                        mode,
                        run,
                        round,
                        colors,
                    };
                    self.say_all(&begin);
                }
                Note::Tick { said, away, used } => {
                    let people = session.seats.iter().filter(|s| !s.bot).count();
                    let said = said[..people.min(said.len())].to_vec();
                    let bits = away.iter().take(people).enumerate();
                    let away = bits.fold(0, |a, (i, gone)| a | u8::from(*gone) << i);
                    self.batch.push((Turn { said, away }, used));
                    if self.batch.len() >= TICKS_EACH {
                        self.flush(session);
                    }
                }
                Note::Check(hash) => {
                    self.flush(session);
                    self.say_all(&ToFriend::Check(hash));
                }
            }
        }
    }

    fn say_all(&mut self, what: &ToFriend) {
        let along = (1..MOST).filter(|c| self.along[*c]);
        self.out.extend(along.map(|c| (c, what.clone())));
    }

    fn flush(&mut self, session: &Session) {
        let batch = std::mem::take(&mut self.batch);
        let Some((_, used)) = batch.last() else {
            return;
        };
        let turns: Vec<Turn> = batch.iter().map(|(t, _)| t.clone()).collect();
        for color in (1..MOST).filter(|c| self.along[*c]) {
            let who = session.seats.iter().position(|s| s.color == color);
            let used = who.and_then(|w| used.get(w)).copied().unwrap_or(0);
            self.out.push((color, ToFriend::Ticks(used, turns.clone())));
        }
    }
}

/// How a friend's device stands with the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    /// Nothing heard from the host yet.
    #[default]
    Joining,
    /// In the room, and in from the next game on.
    Waiting,
    Playing,
    /// The room is full.
    Full,
    /// This page and the host's are different builds of the game.
    Foreign,
}

/// A friend's end.
#[derive(Default)]
pub struct Friend {
    pub standing: Standing,
    color: usize,
    /// The game as the host has told it.
    truth: Option<Box<Session>>,
    /// What everyone said last, as far as is known.
    said: Vec<Command>,
    /// What this player's hands have said that the host has not yet used, by number, and how many
    /// have been sent.
    ahead: VecDeque<(u8, Command)>,
    next: u8,
    unsent: Vec<Command>,
    /// Whether anything was heard since the picture was last put right.
    stale: bool,
    sound: Sound,
}

impl Friend {
    /// Takes in a message. `shown` is the session on this screen.
    pub fn told(&mut self, shown: &mut Session, what: ToFriend) {
        match what {
            ToFriend::Hello(color) => {
                self.color = color;
                shown.online = Some(color);
                self.wait();
            }
            ToFriend::Foreign => self.standing = Standing::Foreign,
            ToFriend::Full => self.standing = Standing::Full,
            ToFriend::Begin {
                stage,
                mode,
                run,
                round,
                colors,
            } => {
                self.wait();
                if !colors.contains(&self.color) {
                    return;
                }
                let mut truth = Box::new(Session::new());
                for s in [&mut *truth, shown] {
                    s.online = Some(self.color);
                    s.mode = mode;
                    s.run = run.wrapping_sub(1);
                    s.bout.round = round;
                    s.seat(&colors);
                    s.begin(stage);
                    s.notes.clear();
                }
                self.said = vec![Command::default(); colors.len()];
                self.truth = Some(truth);
                self.standing = Standing::Playing;
            }
            ToFriend::Ticks(used, turns) => {
                let Some(truth) = &mut self.truth else {
                    return;
                };
                for turn in turns {
                    truth.play(&turn, &mut self.sound);
                    self.said = turn.said;
                }
                let is_used = |n: u8| (1..=127).contains(&used.wrapping_sub(n));
                while self.ahead.front().is_some_and(|(n, _)| is_used(*n)) {
                    self.ahead.pop_front();
                }
                self.stale = true;
            }
            ToFriend::Check(hash) => {
                let same = |t: &Session| t.sim.hash() as u32 == hash;
                if self.truth.as_ref().is_some_and(|t| !same(t)) {
                    // It has gone another way and never comes back; the next game starts level.
                    self.wait();
                }
            }
        }
    }

    /// Out of step until the host begins something.
    fn wait(&mut self) {
        *self = Friend {
            standing: Standing::Waiting,
            color: self.color,
            ..Friend::default()
        };
    }

    /// The host cannot be heard: what it says when it is back is of a game half missed.
    pub fn lost(&mut self) {
        self.wait();
        self.standing = Standing::Joining;
    }

    /// Whether the host has gone quiet with the game on.
    pub fn is_stuck(&self) -> bool {
        self.standing == Standing::Playing && self.ahead.len() >= AHEAD
    }

    /// Runs `ticks` more of the picture with the player's hand as `shown` has it. The sounds are
    /// the game's own, when they are sure to have happened.
    pub fn run_on(&mut self, shown: &mut Session, ticks: u32) -> Sound {
        let Some(truth) = &self.truth else {
            return Sound::default();
        };
        if std::mem::take(&mut self.stale) {
            shown.follow(truth, &self.said, self.ahead.iter().map(|(_, c)| *c));
        }
        for _ in 0..ticks {
            if self.ahead.len() >= AHEAD {
                break;
            }
            let own = shown
                .seats
                .get(shown.me)
                .map_or(Default::default(), |s| s.hand);
            let own = Command::new(shown.way(own.0), own.1);
            self.ahead.push_back((self.next, own));
            self.next = self.next.wrapping_add(1);
            self.unsent.push(own);
            shown.foresee(&self.said, own);
            shown.moved();
        }
        std::mem::take(&mut self.sound)
    }

    /// What to send the host.
    pub fn say(&mut self, shown: &Session) -> Vec<HandsSaid> {
        if self.unsent.len() < TICKS_EACH {
            return Vec::new();
        }
        let said = std::mem::take(&mut self.unsent);
        let from = self.next.wrapping_sub(said.len() as u8);
        let each = said.chunks(HANDS_EACH).enumerate();
        each.map(|(i, said)| HandsSaid {
            run: shown.run,
            from: from.wrapping_add((i * HANDS_EACH) as u8),
            said: said.to_vec(),
        })
        .collect()
    }
}

impl Session {
    /// Runs one tick as the host did.
    fn play(&mut self, turn: &Turn, sound: &mut Sound) {
        for (i, seat) in self.seats.iter_mut().enumerate().take(MOST) {
            seat.away = turn.away >> i & 1 == 1;
        }
        self.run_tick(&turn.said, sound);
        self.look_on(1.0 / HZ as f32, sound);
    }

    /// Runs the marbles, and nothing of the rules, on by a tick.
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

    /// Goes to where `truth` is, and on from there with what this player's hands have said since.
    /// What was drawn somewhere else slides over.
    fn follow(&mut self, truth: &Session, said: &[Command], ahead: impl Iterator<Item = Command>) {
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
        if !self.sim.restore(&truth.sim.save()) {
            return;
        }
        for own in ahead {
            self.foresee(said, own);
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
}

/// Something is `by` from where it was thought to be: it is drawn there still, for now.
fn slide(off: &mut Vec3, by: Vec3) {
    *off -= by;
    if off.length() > JUMP {
        *off = Vec3::ZERO;
    }
}
