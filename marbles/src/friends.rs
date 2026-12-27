//! A game with friends, each on their own screen. One device is the host: its `Session` is the
//! game (`hosting`), and it tells the others (`turns`) which game begins and what every player's
//! hands said in every tick. Here is a friend's end. It runs the same ticks from that, a moment
//! late (`Friend::truth`), and shows a copy of it run on ahead with what this player's own hands
//! have said since: so their marble answers at once, and is put right gently when the others turn
//! out to have done something else. Nobody waits for a slow connection: a player who is not heard
//! goes on as they were for a moment, and then lets go.
//!
//! Someone who came late, and has no marble in the game now on, looks on: they see it as the
//! host has told it, a moment behind so that it runs evenly.
//!
//! Every device keeps the game's log, so that any of them can go on with it when the host has
//! gone (`Friend::take_over`).
//!
//! Here is what happens at both ends; how the messages travel is `online`.

use std::collections::VecDeque;

use glam::Vec3;

use crate::hosting::{Hosting, KEPT};
use crate::run::{Session, Sound, HZ};
use crate::sim::Command;
use crate::turns::{turns_that_fit, Begin, HandsSaid, ToFriend, ToHost, Turn, HANDS_EACH};

/// How many can play: the host and one for each other colour.
pub const MOST: usize = 8;
/// How far a friend's device runs ahead of the host with nothing heard: then it stops and waits.
const AHEAD: usize = 45;
/// A correction longer than this is a jump, not a slide.
const JUMP: f32 = 1.5;
/// Ticks someone looking on stays behind, and how far behind they catch up from; and the most of
/// them run in a frame.
const BEHIND: usize = 6;
const LATE: usize = 15;
const HASTE: usize = 40;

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

/// How a friend's device stands with the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    /// Nothing heard from the host yet.
    #[default]
    Joining,
    /// In the room, and in from the next game on.
    Waiting,
    Playing,
    /// Looking on at a game they came too late for.
    Watching,
    /// The room is full.
    Full,
    /// This page and the host's are different builds of the game.
    Foreign,
}

/// A friend's end.
#[derive(Default)]
pub struct Friend {
    pub standing: Standing,
    /// Their colour, and the host's: none if the host is a big screen.
    color: Option<usize>,
    host: Option<usize>,
    /// The game as the host has told it.
    truth: Option<Box<Session>>,
    /// How it began, and every tick of it since but the first `before`.
    began: Option<Begin>,
    log: VecDeque<Turn>,
    before: u32,
    /// Whose game that is, how many of its ticks are here, and what it came to at the last of them
    /// that is checked.
    id: u16,
    have: u32,
    check: (u32, u32),
    /// The host is further on than what has come: some of it was lost on the way.
    gap: bool,
    /// Another device is the host now, and wants to know who this is and how much it has.
    moved: bool,
    /// The new host asks for what it lacks, from this tick on.
    give: Option<u32>,
    /// The host leaves, and this friend is to go on.
    named: bool,
    /// What the new host counts before the game goes on.
    count: Option<u8>,
    /// Ticks since the host was heard, and whether the game is over.
    silent: usize,
    over: bool,
    /// The run this device could not follow.
    skip: Option<u8>,
    /// What everyone said last, as far as is known.
    said: Vec<Command>,
    /// What someone looking on has still to be shown.
    later: VecDeque<Turn>,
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
    /// Someone who had this colour here before.
    pub fn back(color: usize) -> Friend {
        Friend {
            color: Some(color),
            ..Friend::default()
        }
    }

    pub fn color(&self) -> Option<usize> {
        self.color
    }

    /// Takes in a message. `shown` is the session on this screen.
    pub fn told(&mut self, shown: &mut Session, what: ToFriend) {
        match what {
            ToFriend::Hello { color, host } => {
                (self.color, self.host) = (Some(color), host);
                shown.online = Some(color);
                self.wait();
            }
            ToFriend::Foreign => self.standing = Standing::Foreign,
            ToFriend::Full => self.standing = Standing::Full,
            ToFriend::Begin(begin) => self.begin(shown, begin),
            ToFriend::Ticks {
                run,
                from,
                used,
                turns,
            } => self.hear(shown, run, from, used, turns),
            ToFriend::Check(at, hash) => {
                // With something missing it may be the sum of a game this device has yet to hear of.
                if !self.gap && self.check.0 == at && self.check.1 != hash {
                    // It has gone another way and never comes back; the next game starts level.
                    let run = self.truth.as_ref().map(|t| t.run);
                    self.wait();
                    (self.skip, self.gap) = (run, true);
                }
            }
            ToFriend::Night(night) => shown.night = night,
            ToFriend::Still => {}
            ToFriend::Heir => self.named = true,
            ToFriend::NewHost(id, host) => {
                if self.standing != Standing::Joining && id != self.id {
                    (self.moved, self.host) = (true, host);
                }
            }
            ToFriend::Goes(id, host) => {
                (self.id, self.host) = (id, host);
                // What the last host had not used is of no use to this one.
                self.ahead.clear();
                self.unsent.clear();
                self.next = 0;
                (self.moved, self.gap, self.stale) = (false, false, true);
                self.named = false;
                self.silent = 0;
            }
            ToFriend::Give(from) => self.give = Some(from),
            ToFriend::Count(n) => self.count = (n > 0).then_some(n),
        }
    }

    fn begin(&mut self, shown: &mut Session, begin: Begin) {
        self.wait();
        let Some(color) = self.color else { return };
        let plays = begin.colors.contains(&color);
        let mut truth = Box::new(Session::new());
        for s in [&mut *truth, shown] {
            s.online = Some(color);
            s.watching = !plays;
            s.follow_host();
            s.mode = begin.mode;
            s.run = begin.run.wrapping_sub(1);
            s.bout.round = begin.round;
            s.seat(&begin.colors);
            s.begin(begin.stage);
            s.hurry = begin.hurry;
            if begin.pack {
                s.sim.keep_together();
            }
        }
        self.said = vec![Command::default(); begin.colors.len()];
        self.truth = Some(truth);
        self.id = begin.id;
        self.began = Some(begin);
        self.standing = match plays {
            true => Standing::Playing,
            false => Standing::Watching,
        };
    }

    fn hear(&mut self, shown: &Session, run: u8, from: u32, used: u8, turns: Vec<Turn>) {
        let Some(truth) = self.truth.as_mut().filter(|t| t.run == run) else {
            // A game whose beginning never came.
            self.gap |= self.skip != Some(run);
            return;
        };
        self.gap = from > self.have;
        if self.gap {
            return;
        }
        for turn in turns.into_iter().skip((self.have - from) as usize) {
            if shown.watching {
                // They hear it when they see it.
                truth.play(&turn, &mut Sound::default());
                self.later.push_back(turn.clone());
            } else {
                truth.play(&turn, &mut self.sound);
            }
            self.said.clone_from(&turn.said);
            self.log.push_back(turn);
            if self.log.len() > KEPT {
                self.log.pop_front();
                self.before += 1;
            }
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

    /// What to tell the host this device has, when there is something it needs.
    pub fn wants(&self) -> Option<Has> {
        let run = self.truth.as_ref().map(|t| t.run);
        let ticks = |run| Has::Ticks {
            id: self.id,
            run,
            ticks: self.have,
        };
        let follows = matches!(self.standing, Standing::Playing | Standing::Watching);
        match (self.standing, run) {
            (Standing::Joining | Standing::Full, _) => Some(Has::Nothing),
            (Standing::Foreign, _) => None,
            _ if self.gap && self.skip.is_some() => Some(Has::Lost),
            (_, Some(run)) if self.moved => Some(ticks(run)),
            (Standing::Waiting, _) if self.gap || self.moved => Some(Has::Nothing),
            (Standing::Waiting, _) => Some(Has::Here),
            // After the end nothing more comes, so there is no telling whether the host still
            // knows of this one.
            (_, Some(run)) if follows && (self.gap || self.over || self.is_stuck()) => {
                Some(ticks(run))
            }
            _ => None,
        }
    }

    /// The host has been told. That one is lost needs no answer.
    pub fn asked(&mut self) {
        if self.skip.is_some() {
            self.gap = false;
        }
        if self.standing == Standing::Waiting {
            self.moved = false;
        }
    }

    /// Whether a new host waits to hear who this is.
    pub fn has_moved(&self) -> bool {
        self.moved
    }

    /// Out of step until the host begins something.
    fn wait(&mut self) {
        *self = Friend {
            standing: Standing::Waiting,
            color: self.color,
            host: self.host,
            id: self.id,
            count: self.count,
            ..Friend::default()
        };
    }

    /// Whether it needs something of the host to go on, rather than only to be known of.
    pub fn is_missing(&self) -> bool {
        self.gap || self.moved || self.is_stuck()
    }

    /// Whether the host has gone quiet with the game on.
    pub fn is_stuck(&self) -> bool {
        let follows = matches!(self.standing, Standing::Playing | Standing::Watching);
        follows && self.silent >= AHEAD
    }

    /// The number a new host counts before the game goes on.
    pub fn count(&self) -> Option<u8> {
        self.count
    }

    /// Whether the host said on its way out that this one is to go on.
    pub fn is_named(&self) -> bool {
        self.named
    }

    /// If the host is gone, which of those left this one is, from 0, to go on in its place: they
    /// ask for the room one after another. None if this device cannot, or a big screen is the
    /// host: its players are all there.
    pub fn turn_to_host(&self) -> Option<usize> {
        if self.standing == Standing::Joining {
            // Nobody has answered at all: the game is this one's, last of all. If it is a big
            // screen's after all, the relay says no.
            return Some(2 * MOST);
        }
        let color = self.color.filter(|_| self.host.is_some())?;
        let Some(truth) = &self.truth else {
            return (self.standing == Standing::Waiting).then_some(MOST + color);
        };
        let people = truth.seats.iter().filter(|s| !s.bot && !s.away);
        let left = people.filter(|s| Some(s.color) != self.host);
        let mut left = left.map(|s| s.color);
        Some(left.position(|c| c == color).unwrap_or(MOST + color))
    }

    /// Goes on with the game in the host's place, as host number `id`: `shown` is the game now, as
    /// far as this device was told. With none to go on with, it opens the lobby.
    pub fn take_over(mut self, shown: &mut Session, id: u16) -> Hosting {
        let own = self.color.unwrap_or(0);
        let mut expect = [false; MOST];
        if let Some(truth) = self.truth.take() {
            for s in truth.seats.iter().filter(|s| !s.bot && !s.away) {
                expect[s.color] = s.color != own && Some(s.color) != self.host;
            }
            shown.become_host(own);
            shown.adopt(*truth);
        } else {
            shown.become_host(own);
            shown.seat(&[own]);
            shown.wait_in_lobby();
        }
        let new = Hosting::new(id, Some(own));
        Hosting::after(self.id, new, self.began, self.before, self.log, expect)
    }

    /// Runs `ticks` more of the picture with the player's hand as `shown` has it. The sounds are
    /// the game's own, when they are sure to have happened.
    pub fn run_on(&mut self, shown: &mut Session, ticks: u32) -> Sound {
        let Some(truth) = &self.truth else {
            return Sound::default();
        };
        if shown.watching {
            return self.look_on(shown, ticks);
        }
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
            // While a new host listens and counts, everything stands still.
            if self.ahead.len() >= AHEAD || self.moved || self.count.is_some() {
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

    /// Shows someone with no marble in it `ticks` more of the game, or more when they are far
    /// behind.
    fn look_on(&mut self, shown: &mut Session, ticks: u32) -> Sound {
        let mut sound = Sound::default();
        self.silent += ticks as usize;
        let waiting = self.later.len();
        let run = match waiting {
            // It runs on evenly once it has begun, down to the last there is.
            n if n > LATE => (n - BEHIND).min(HASTE),
            _ => (ticks as usize).min(waiting),
        };
        for turn in self.later.drain(..run) {
            shown.run_as(&turn, &mut sound);
        }
        self.over = shown.is_over() && self.later.is_empty();
        if self.over {
            self.silent = 0;
        }
        sound.hits.truncate(8);
        shown.look_at_first();
        sound
    }

    /// What to send the host.
    pub fn say(&mut self, shown: &Session) -> Vec<ToHost> {
        let mut out = Vec::new();
        if let (Some(from), Some(run)) = (self.give.take(), self.truth.as_ref().map(|t| t.run)) {
            let players = self.log.front().map_or(0, |t| t.said.len());
            let first = from.max(self.before) - self.before;
            let turns: Vec<Turn> = self.log.iter().skip(first as usize).cloned().collect();
            let mut from = from.max(self.before);
            for turns in turns.chunks(turns_that_fit(players)) {
                let turns = turns.to_vec();
                let many = turns.len() as u32;
                out.push(ToHost::Ticks { run, from, turns });
                from += many;
            }
        }
        if self.unsent.len() < 2 {
            return out;
        }
        let said = std::mem::take(&mut self.unsent);
        let from = self.next.wrapping_sub(said.len() as u8);
        let each = said.chunks(HANDS_EACH).enumerate();
        out.extend(each.map(|(i, said)| {
            ToHost::Hands(HandsSaid {
                run: shown.run,
                from: from.wrapping_add((i * HANDS_EACH) as u8),
                said: said.to_vec(),
            })
        }));
        out
    }
}

impl Session {
    /// Runs one tick as the host did, cameras and all.
    pub(crate) fn play(&mut self, turn: &Turn, sound: &mut Sound) {
        self.run_as(turn, sound);
        self.look_on(1.0 / HZ as f32, sound);
    }

    /// Runs one tick as the host did.
    fn run_as(&mut self, turn: &Turn, sound: &mut Sound) {
        for (i, seat) in self.seats.iter_mut().enumerate().take(MOST) {
            seat.away = turn.away >> i & 1 == 1;
        }
        self.run_tick(&turn.said, sound);
    }

    /// Someone with no marble in the game looks at whoever is out in front.
    pub(crate) fn look_at_first(&mut self) {
        let racing = |i: &usize| !self.seats[*i].away && self.seats[*i].place.is_none();
        let first = (0..self.seats.len()).filter(racing);
        let far = |i: &usize| (self.sim.state(*i).checkpoint, usize::MAX - i);
        self.me = first.max_by_key(far).unwrap_or(self.me);
    }

    /// This device is the host from now on, its player having the colour `own`.
    pub(crate) fn become_host(&mut self, own: usize) {
        self.online = Some(own);
        self.told = true;
        self.remote = !(1 << own);
    }

    /// This device is told what happens from now on.
    pub(crate) fn follow_host(&mut self) {
        (self.told, self.remote) = (false, 0);
        self.notes.clear();
    }

    /// Goes on with `game` in place of its own, as the host that this device is by now. What
    /// belongs to the device and its player stays.
    fn adopt(&mut self, mut game: Session) {
        // The game as it was told has no picture: that goes on from this device's own.
        self.follow(&game, &[], std::iter::empty());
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
            turned: self.turned,
            told: self.told,
            remote: self.remote,
            ..game
        };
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
        self.rung = self.rung.max(truth.rung);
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
