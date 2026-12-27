//! A game with friends, each on their own screen. One device is the host: its `Session` is the
//! game, and it tells the others (`turns`) which game begins and what every player's hands said in
//! every tick. A friend's device runs the same ticks from that, a moment late (`Friend::truth`),
//! and shows a copy of it run on ahead with what this player's own hands have said since: so their
//! marble answers at once, and is put right gently when the others turn out to have done
//! something else. Nobody waits for a slow connection: a player who is not heard goes on as they
//! were for a moment, and then lets go. The host keeps the game's log, so a friend who missed some of
//! it says how much they have and is sent the rest.
//!
//! Here is what happens at both ends; how the messages travel is `online`.

use std::collections::VecDeque;

use glam::Vec3;

use crate::run::{Seat, Session, Sound, Stage, HZ};
use crate::sim::Command;
use crate::turns::{turns_that_fit, HandsSaid, Note, ToFriend, Turn, HANDS_EACH};

/// How many can play: the host and one for each other colour.
pub const MOST: usize = 8;
/// What a friend has sent may pile up by this much when it comes in bursts. More is skipped, or
/// they would play that far behind.
const PILE: usize = 6;
/// More than any friend has to say at once.
const HOARD: usize = 64;
/// Ticks a friend is not heard for before their hand is let go, and before nobody waits for them:
/// their phone is locked, or the page behind another.
const SILENT: u32 = HZ * 3 / 4;
const GONE: u32 = HZ * 6;
/// How far a friend's device runs ahead of the host with nothing heard: then it stops and waits.
const AHEAD: usize = 45;
/// A correction longer than this is a jump, not a slide.
const JUMP: f32 = 1.5;
/// Ticks of a game kept, for whoever missed some: five minutes.
const KEPT: usize = (HZ * 300) as usize;
/// Messages the host may send for each tick, and at once. The relay lets 300 a second by, and 100
/// at once; a connection that hiccups delivers more than was sent.
const RATE: f32 = 4.4;
const BURST: f32 = 30.0;
/// Ticks behind the host that a friend is still all but level.
const LEVEL: u32 = 12;

impl Seat {
    /// What a friend's hands say this tick.
    pub(crate) fn take(&mut self) -> Command {
        self.quiet = self.quiet.saturating_add(1);
        if self.away {
            self.queue.clear();
            self.last = Command::default();
            return self.last;
        }
        while self.queue.len() > PILE {
            self.queue.pop_front();
        }
        if let Some((n, next)) = self.queue.pop_front() {
            self.last = next;
            self.used = n.wrapping_add(1);
        } else if self.quiet > SILENT {
            self.last = Command::default();
        }
        self.last
    }
}

/// How far each friend is with the game now on, as they said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Has {
    /// Nothing of it.
    Nothing,
    /// Nothing, and they know: they are here for the next. The host may have lost sight of them.
    Here,
    /// This many ticks of the host's game `id`, in its `run`.
    Ticks { id: u16, run: u8, ticks: u32 },
    /// They cannot follow this one: their device made something else of it.
    Lost,
}

/// The host's end: a friend's colour is 1 to 7, the host's own being 0. It keeps a log of the game,
/// and sends each friend what comes after what they have: so whatever was lost on the way, or
/// missed while a phone was locked, is only late.
#[derive(Default)]
pub struct Hosting {
    /// Which host this is: a room can outlive the page that opened it.
    id: u16,
    /// Who is in the room, by colour, and who of them follows the game now on.
    here: [bool; MOST],
    along: [bool; MOST],
    /// How the game began, and the ticks since, without the first `before`; what `Sim::hash` was
    /// after some of them.
    began: Option<ToFriend>,
    log: VecDeque<(Turn, Vec<u8>)>,
    before: u32,
    checks: VecDeque<(u32, u32)>,
    /// How many ticks each friend has been sent.
    sent: [u32; MOST],
    /// Messages that may still go, and who of those far behind is served first.
    room: f32,
    first: usize,
    out: Vec<(usize, ToFriend)>,
}

impl Hosting {
    pub fn new(id: u16) -> Hosting {
        Hosting {
            id,
            ..Hosting::default()
        }
    }

    /// A friend is here, or back, or has missed something.
    pub fn came(&mut self, session: &mut Session, color: usize, has: Has) {
        if color == 0 || color >= MOST {
            return;
        }
        self.here[color] = true;
        let run = session.run;
        let mut people = session.seats.iter_mut();
        let seat = people.find(|s| s.color == color && !s.bot);
        match has {
            Has::Ticks { id, run: r, ticks }
                if seat.is_some()
                    && (id, r) == (self.id, run)
                    && (self.before..=self.end()).contains(&ticks) =>
            {
                self.along[color] = true;
                self.sent[color] = ticks;
                if let Some(seat) = seat {
                    seat.quiet = 0;
                }
            }
            Has::Lost => self.along[color] = false,
            Has::Here => {}
            _ => {
                self.out.push((color, ToFriend::Hello(color)));
                // A lobby begins anew for them (`gather`). A game they were in they can catch up
                // with, if all of it is still here.
                let all = self.before == 0 && session.stage != Stage::Lobby;
                self.along[color] = false;
                if let (Some(seat), Some(began), true) = (seat, &self.began, all) {
                    self.out.push((color, began.clone()));
                    self.along[color] = true;
                    self.sent[color] = 0;
                    seat.queue.clear();
                    (seat.used, seat.quiet) = (0, 0);
                }
            }
        }
    }

    pub fn went(&mut self, color: usize) {
        if color < MOST {
            self.here[color] = false;
            self.along[color] = false;
        }
    }

    /// Takes in what a friend's hands said.
    pub fn heard(&mut self, session: &mut Session, color: usize, hands: &HandsSaid) {
        if hands.run != session.run || self.along.get(color) != Some(&true) {
            return;
        }
        let mut people = session.seats.iter_mut();
        if let Some(seat) = people.find(|s| s.color == color && !s.bot) {
            seat.quiet = 0;
            let numbers = (0..=255u8).map(|i| hands.from.wrapping_add(i));
            seat.queue.extend(numbers.zip(hands.said.iter().copied()));
            let over = seat.queue.len().saturating_sub(HOARD);
            seat.queue.drain(..over);
        }
    }

    /// Everyone who could play now, the host first.
    pub fn colors(&self) -> Vec<usize> {
        (0..MOST).filter(|c| *c == 0 || self.here[*c]).collect()
    }

    /// Before a frame's ticks: a lobby begins anew when someone comes or goes, and a game does not
    /// wait for whoever has gone or is not heard.
    pub fn gather(&mut self, session: &mut Session) {
        let colors = self.colors();
        let news = !session.seats.iter().map(|s| &s.color).eq(&colors)
            || colors.iter().any(|c| *c != 0 && !self.along[*c]);
        if session.stage == Stage::Lobby && news {
            // Whoever is choosing a game meanwhile goes on choosing.
            let picking = session.picking;
            session.seat(&colors);
            session.wait_in_lobby();
            session.picking = picking;
            // Whoever is new is told when this is sent; nobody is new twice.
            self.write(session);
        }
        for seat in session.seats.iter_mut().filter(|s| !s.bot) {
            seat.away = seat.color != 0 && (!self.along[seat.color] || seat.quiet > GONE);
        }
    }

    /// Ticks the game has had.
    fn end(&self) -> u32 {
        self.before + self.log.len() as u32
    }

    /// After a frame's `ticks`: what to send, and to which colour.
    pub fn tell(&mut self, session: &mut Session, ticks: u32) -> Vec<(usize, ToFriend)> {
        self.write(session);
        self.room = (self.room + RATE * ticks as f32).min(BURST);
        let friends = self.along.iter().filter(|a| **a).count();
        // Many friends are told a little less often. Nothing is held back once a game is over.
        let least = match friends {
            _ if session.is_over() => 1,
            0..=4 => 2,
            _ => 3,
        };
        let players = self.log.front().map_or(0, |(t, _)| t.said.len());
        let most = turns_that_fit(players) as u32;
        let end = self.end();
        // A message each in turn: first those who are level, so that nobody is held up by whoever
        // catches up, and then the rest, each frame another of them first.
        self.first = (self.first + 1) % MOST;
        let mut order: Vec<usize> = (1..MOST).filter(|c| self.along[*c]).collect();
        order.sort_by_key(|c| {
            let far = end.saturating_sub(self.sent[*c]) > LEVEL;
            (far, if far { (c + self.first) % MOST } else { *c })
        });
        loop {
            let mut any = false;
            for &color in &order {
                let from = self.sent[color].max(self.before);
                if end - from < least || self.room < 1.0 {
                    continue;
                }
                any = true;
                self.room -= 1.0;
                let to = end.min(from + most);
                let who = session.seats.iter().position(|s| s.color == color);
                let part = (from - self.before) as usize..(to - self.before) as usize;
                let turns: Vec<Turn> = self.log.range(part.clone()).map(|l| l.0.clone()).collect();
                let used = self.log.range(part).next_back().map(|l| &l.1);
                let used = who.and_then(|w| used?.get(w)).copied().unwrap_or(0);
                let run = session.run;
                self.out.push((
                    color,
                    ToFriend::Ticks {
                        run,
                        from,
                        used,
                        turns,
                    },
                ));
                let due = self
                    .checks
                    .iter()
                    .filter(|(at, _)| (from + 1..=to).contains(at));
                self.out
                    .extend(due.map(|(at, hash)| (color, ToFriend::Check(*at, *hash))));
                self.sent[color] = to;
            }
            if !any {
                break;
            }
        }
        std::mem::take(&mut self.out)
    }

    /// Writes down what the session did.
    fn write(&mut self, session: &mut Session) {
        for note in std::mem::take(&mut session.notes) {
            match note {
                Note::Begin {
                    stage,
                    mode,
                    run,
                    round,
                    colors,
                } => {
                    self.log.clear();
                    self.checks.clear();
                    (self.before, self.sent) = (0, [0; MOST]);
                    self.along = std::array::from_fn(|c| self.here[c] && colors.contains(&c));
                    let begin = ToFriend::Begin {
                        id: self.id,
                        stage,
                        mode,
                        run,
                        round,
                        colors,
                    };
                    let along = (1..MOST).filter(|c| self.along[*c]);
                    self.out.extend(along.map(|c| (c, begin.clone())));
                    self.began = Some(begin);
                }
                Note::Tick { said, away, used } => {
                    let people = session.seats.iter().filter(|s| !s.bot).count();
                    let said = said[..people.min(said.len())].to_vec();
                    let bits = away.iter().take(people).enumerate();
                    let away = bits.fold(0, |a, (i, gone)| a | u8::from(*gone) << i);
                    self.log.push_back((Turn { said, away }, used));
                    if self.log.len() > KEPT {
                        self.log.pop_front();
                        self.before += 1;
                    }
                }
                Note::Check(hash) => {
                    self.checks.push_back((self.end(), hash));
                    if self.checks.len() > KEPT / HZ as usize {
                        self.checks.pop_front();
                    }
                }
            }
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
    /// Whose game that is, how many of its ticks are here, and what it came to at the last of them
    /// that is checked.
    id: u16,
    have: u32,
    check: (u32, u32),
    /// The host is further on than what has come: some of it was lost on the way.
    gap: bool,
    /// Ticks since the host was heard, and whether the game is over.
    silent: usize,
    over: bool,
    /// The run this device could not follow.
    skip: Option<u8>,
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
                id,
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
                self.id = id;
                self.standing = Standing::Playing;
            }
            ToFriend::Ticks {
                run,
                from,
                used,
                turns,
            } => {
                let Some(truth) = self.truth.as_mut().filter(|t| t.run == run) else {
                    // A game whose beginning never came.
                    self.gap |= self.skip != Some(run);
                    return;
                };
                self.gap = from > self.have;
                if self.gap {
                    return;
                }
                let new = turns.into_iter().skip((self.have - from) as usize);
                for turn in new {
                    truth.play(&turn, &mut self.sound);
                    self.said = turn.said;
                    self.have += 1;
                    self.silent = 0;
                    // The host is not waiting for these: they never reached it.
                    if self.ahead.len() >= AHEAD {
                        self.ahead.pop_front();
                    }
                    if truth.sim.tick.is_multiple_of(HZ) {
                        self.check = (self.have, truth.sim.hash() as u32);
                    }
                }
                // Catching up is not heard all at once.
                self.sound.hits.truncate(8);
                let is_used = |n: u8| (1..=127).contains(&used.wrapping_sub(n));
                while self.ahead.front().is_some_and(|(n, _)| is_used(*n)) {
                    self.ahead.pop_front();
                }
                self.stale = true;
            }
            ToFriend::Check(at, hash) => {
                // With something missing it may be the sum of a game this device has yet to hear of.
                if !self.gap && self.check.0 == at && self.check.1 != hash {
                    // It has gone another way and never comes back; the next game starts level.
                    let run = self.truth.as_ref().map(|t| t.run);
                    self.wait();
                    (self.skip, self.gap) = (run, true);
                }
            }
        }
    }

    /// What to tell the host this device has, when there is something it needs.
    pub fn wants(&self) -> Option<Has> {
        let run = self.truth.as_ref().map(|t| t.run);
        match (self.standing, run) {
            (Standing::Joining | Standing::Full, _) => Some(Has::Nothing),
            (Standing::Waiting | Standing::Playing, _) if self.gap && self.skip.is_some() => {
                Some(Has::Lost)
            }
            (Standing::Waiting, _) if self.gap => Some(Has::Nothing),
            (Standing::Waiting, _) => Some(Has::Here),
            // After the end nothing more comes, so there is no telling whether the host still
            // knows of this one.
            (Standing::Playing, Some(run)) if self.gap || self.over || self.is_stuck() => {
                Some(Has::Ticks {
                    id: self.id,
                    run,
                    ticks: self.have,
                })
            }
            _ => None,
        }
    }

    /// The host has been told. That one is lost needs no answer.
    pub fn asked(&mut self) {
        if self.skip.is_some() {
            self.gap = false;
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

    /// Whether it needs something of the host to go on, rather than only to be known of.
    pub fn is_missing(&self) -> bool {
        self.gap || self.is_stuck()
    }

    /// Whether the host has gone quiet with the game on.
    pub fn is_stuck(&self) -> bool {
        self.standing == Standing::Playing && self.silent >= AHEAD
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
        self.over = shown.is_over();
        if self.over {
            // There is nothing more to come, or to do.
            self.silent = 0;
            self.ahead.clear();
            self.unsent.clear();
            return std::mem::take(&mut self.sound);
        }
        self.silent += ticks as usize;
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
        if self.unsent.len() < 2 {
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
