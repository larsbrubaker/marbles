//! Playing with friends on their own screens, over the internet: the room they meet in, through
//! gfg-pad's relay, whichever end this device is. What is said and what comes of it is `friends`.
//!
//! An invitation is the game's page with `?friend=<room>` on it. A friend's device speaks first
//! and says which build of the game it is, so a phone that is only a controller for this screen's
//! last game (`party`) is never taken for a player.
//!
//! The host opens the room to its friends: when it leaves, or is not heard from, they ask the relay
//! for the room one after another, and it gives it to one of them. The rest say who they are, and
//! the game goes on. A host that was only away finds the room taken, and is a friend from then on.

use gfg_pad::qr::QrCode;
use gfg_pad::{Heard, Host, Pad, State, SEATS};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::friends::{Friend, Has, Standing, MOST};
use crate::hosting::Hosting;
use crate::night::Night;
use crate::run::{Action, Session, Sound, Stage, HZ};
use crate::turns::{ToFriend, ToHost};
use crate::wire::ToGame;

/// Seconds between a friend's greetings while the host has not answered, and between asking again
/// for what was missed.
const GREET: f64 = 2.5;
const AGAIN: f64 = 1.0;
/// Seconds without a word from the host before somebody goes on in its place: once the room says it
/// is gone, which may only be a connection that blinked, and while it is still there but silent, as a locked phone is. The relay gives the room
/// away after two.
const LEFT: f64 = 2.0;
const SILENT: f64 = 2.3;
/// Seconds between one friend asking for the room and the next, so that they do not all ask.
const APART: f64 = 0.3;
/// Seconds a friend waits for the relay's answer, and before asking again after a no.
const ANSWER: f64 = 4.0;
const REFUSED: f64 = 1.5;

/// What everyone in a room can hand on to one more friend.
pub struct Invitation {
    /// What a phone's camera reads to join, and the same address to send.
    pub code: QrCode,
    pub page: String,
}

impl Invitation {
    pub(crate) fn to(site: &str, path: &str, room: &str) -> Option<Invitation> {
        let page = format!("{}{path}?friend={room}", site.trim_end_matches('/'));
        Some(Invitation {
            code: QrCode::encode(&page).ok()?,
            page,
        })
    }
}

/// The host's end of the room.
struct Hosts {
    host: Host,
    hosting: Hosting,
    colors: Colors,
    /// Whether the room was this device's at some time: if it is not now, another has it.
    had: bool,
}

/// A friend's end of it.
struct Joins {
    pad: Pad,
    friend: Friend,
    /// When it last greeted the host, and last heard a word from it.
    greeted: f64,
    heard: f64,
    /// Asking for the room, the host being gone, since when; and not to be asked again before.
    claim: Option<(Host, f64)>,
    patient: f64,
    /// Whether it asked and did not get the room. The relay may have given it all the same, too
    /// late or only until the next asked, and then this seat is gone.
    missed: bool,
}

impl Joins {
    fn new(pad: Pad, friend: Friend) -> Joins {
        Joins {
            pad,
            friend,
            greeted: f64::NEG_INFINITY,
            heard: f64::NAN,
            claim: None,
            patient: f64::NEG_INFINITY,
            missed: false,
        }
    }

    /// Has a seat again, with what it knew of the game.
    fn back_in(&mut self, pad: Pad) {
        (self.pad, self.missed) = (pad, false);
        (self.greeted, self.heard) = (f64::NEG_INFINITY, f64::NAN);
    }

    /// Whether it is this device's turn to go on in the host's place.
    fn is_next(&self, now: f64) -> bool {
        // With its own connection gone it cannot tell.
        if self.pad.state() != State::Open || now < self.patient {
            return false;
        }
        let Some(turn) = self.friend.turn_to_host() else {
            return false;
        };
        let quiet = now - self.heard;
        match self.pad.is_heard() {
            true => quiet > SILENT + APART * turn as f64,
            false => self.friend.is_named() || quiet > LEFT + APART * turn as f64,
        }
    }

    /// The room, once it is this device's, with the news it opened with.
    fn claims(&mut self, now: f64) -> Option<(Host, Vec<Heard>)> {
        if let Some((mut host, since)) = self.claim.take() {
            let news = host.poll(now);
            if host.is_ours() {
                return Some((host, news));
            }
            if host.state() == State::Taken || now - since > ANSWER {
                self.missed = true;
                self.patient = now + REFUSED;
            } else {
                self.claim = Some((host, since));
            }
        } else if self.is_next(now) {
            self.claim = self.pad.claim().map(|host| (host, now));
        }
        None
    }

    /// Runs a frame of `ticks` ticks.
    fn advance(&mut self, session: &mut Session, ticks: u32, now: f64) -> Sound {
        let said = self.pad.poll(now);
        if !self.pad.is_heard() {
            // What it has of the game it keeps: the host may be back with the same one.
            self.greeted = f64::NEG_INFINITY;
        }
        if !said.is_empty() || self.pad.state() != State::Open || self.heard.is_nan() {
            self.heard = now;
        }
        let moved = self.friend.has_moved();
        for what in said.iter().filter_map(|b| ToFriend::read(b)) {
            self.friend.told(session, what);
        }
        if self.friend.has_moved() && !moved {
            // The new host waits to hear who this is.
            self.greeted = f64::NEG_INFINITY;
        }
        if let Some(has) = self.friend.wants() {
            let missed = self.friend.is_missing() && has != Has::Nothing;
            let wait = if missed { AGAIN } else { GREET };
            let hi = ToHost::Hi(crate::turns::build(), self.friend.color(), has);
            if now - self.greeted > wait && self.pad.say(&hi.bytes()) {
                self.greeted = now;
                self.friend.asked();
            }
        }
        if let Some(night) = &mut session.night {
            night.age += ticks as f32 / HZ as f32;
        }
        let sound = self.friend.run_on(session, ticks);
        for what in self.friend.say(session) {
            self.pad.say(&what.bytes());
        }
        sound
    }

    fn notice(&self) -> Option<(&'static str, &'static str)> {
        let friend = &self.friend;
        let heard = self.pad.is_heard();
        if let Some(n) = friend.count() {
            return Some(counted(n.into()));
        }
        let goes_on = friend.turn_to_host().is_some();
        match friend.standing {
            Standing::Playing | Standing::Watching if friend.is_stuck() && goes_on => {
                Some(("HOLD ON", "Finding out who goes on with the game"))
            }
            Standing::Playing | Standing::Watching if friend.is_stuck() && !heard => {
                Some(("WAITING", "Your friend's game must be open on their screen"))
            }
            Standing::Playing | Standing::Watching if friend.is_stuck() => {
                Some(("WAITING", "Your friend's game has gone quiet"))
            }
            Standing::Playing | Standing::Watching => None,
            Standing::Joining if heard => Some(("JOINING", "Finding your friend's game")),
            Standing::Joining => {
                Some(("JOINING", "Your friend's game must be open on their screen"))
            }
            Standing::Waiting => Some(("YOU ARE IN", "You play from the next game on")),
            Standing::Full => Some(("ROOM FULL", "Eight are playing already")),
            Standing::Foreign => {
                Some(("NEW VERSION", "Both of you: load this page again to get it"))
            }
        }
    }
}

/// What to say while a new host listens (0) or counts.
fn counted(n: u32) -> (&'static str, &'static str) {
    let word = ["HOLD ON", "1", "2", "3"][n.min(3) as usize];
    (word, "The host has left. The game goes on")
}

enum End {
    Host(Box<Hosts>),
    Friend(Box<Joins>),
}

/// Which colour each seat of the room plays. The room gives out all its seats before it gives one
/// again, so someone who comes by two links, or a phone that left long ago, has one for nothing.
#[derive(Default)]
struct Colors {
    /// The host's own.
    own: usize,
    of: [Option<usize>; SEATS],
}

impl Colors {
    fn new(own: usize) -> Colors {
        Colors {
            own,
            ..Colors::default()
        }
    }

    /// The colour of whoever is in this seat: their own, or the one they `had`, or a free one, or
    /// else one whose player is gone; and whether it is what they were before. Whoever had none
    /// is not given one that `plays` in the game now on while there is another: a new host knows
    /// nobody yet, and its player may still be on the way.
    fn give(
        &mut self,
        seat: usize,
        had: Option<usize>,
        is_here: impl Fn(usize) -> bool,
        plays: impl Fn(usize) -> bool,
    ) -> Option<(usize, bool)> {
        if let Some(color) = self.of[seat] {
            return Some((color, true));
        }
        let own = self.own;
        let free = |c: &usize| *c != own && self.seat(*c).is_none();
        let gone = |c: &usize| *c != own && self.seat(*c).is_some_and(|s| !is_here(s));
        // The first host's colour is the last to be given: they may be back for it.
        let mut each = (1..MOST).chain([0]);
        let color = had
            .filter(|c| free(c) || gone(c))
            .or_else(|| each.clone().find(|c| free(c) && !plays(*c)))
            .or_else(|| each.clone().find(free))
            .or_else(|| each.find(gone))?;
        if let Some(gone) = self.seat(color) {
            self.of[gone] = None;
        }
        self.of[seat] = Some(color);
        Some((color, had == Some(color)))
    }

    fn seat(&self, color: usize) -> Option<usize> {
        self.of.iter().position(|c| *c == Some(color))
    }
}

impl Hosts {
    fn new(host: Host, hosting: Hosting, own: usize) -> Hosts {
        Hosts {
            host,
            hosting,
            colors: Colors::new(own),
            had: false,
        }
    }

    /// Runs a frame of `ticks` ticks, with what the room had to say.
    fn advance(&mut self, session: &mut Session, news: Vec<Heard>, ticks: u32, now: f64) -> Sound {
        let (host, hosting, colors) = (&mut self.host, &mut self.hosting, &mut self.colors);
        self.had |= host.is_ours();
        let mut asked = Vec::new();
        // One answer each, however many greetings waited while this page was hidden.
        let mut greeted = [None; SEATS];
        for news in news {
            match news {
                // They say who they are first. If this is a new host they must be asked.
                Heard::Here(seat) | Heard::Away(seat) => {
                    greeted[seat] = None;
                    if let Some(color) = colors.of[seat] {
                        hosting.went(color);
                    }
                    if let Some(hello) = hosting.is_new() {
                        host.say(seat, &hello.bytes());
                    }
                }
                Heard::Said(seat, bytes) => match ToHost::read(&bytes) {
                    Some(ToHost::Hi(build, had, has)) if build == crate::turns::build() => {
                        greeted[seat] = Some((had, has));
                    }
                    Some(ToHost::Hi(..)) => host.say(seat, &ToFriend::Foreign.bytes()),
                    Some(ToHost::Hands(hands)) => {
                        if let Some(color) = colors.of[seat] {
                            hosting.heard(session, color, &hands);
                        }
                    }
                    Some(ToHost::Ticks { run, from, turns }) => {
                        hosting.given(session, run, from, turns);
                    }
                    // Anyone may start the next game; one under way is the host's to stop.
                    Some(ToHost::Ask(what)) => {
                        let color = colors.of[seat];
                        asked.extend(
                            color
                                .filter(|_| session.stage != Stage::Play)
                                .zip(Some(what)),
                        );
                    }
                    // A controller from this screen's last game takes a friend's place.
                    None if ToGame::read(&bytes).is_some() => host.let_go(seat),
                    None => {}
                },
            }
        }
        for (seat, greeting) in greeted.into_iter().enumerate() {
            let Some((had, has)) = greeting else { continue };
            let plays = |c: usize| {
                let mut people = session.seats.iter().filter(|s| !s.bot);
                session.stage != Stage::Lobby && people.any(|s| s.color == c)
            };
            let given = colors.give(seat, had, |s| host.is_here(s), plays);
            match given {
                Some((color, true)) => hosting.came(session, color, has),
                // What they have is of a game they were another colour in.
                Some((color, false)) => hosting.came(session, color, Has::Nothing),
                None => host.say(seat, &ToFriend::Full.bytes()),
            }
        }
        for seat in &mut session.seats {
            seat.hits.clear();
        }
        let run = hosting.may_run(session, ticks);
        if hosting.count().is_none() {
            for (color, what) in asked {
                hosting.act(session, color, what, now);
            }
            hosting.gather(session);
            session.night_on(ticks as f32 / HZ as f32, &hosting.colors());
        }
        let mut sound = Sound::default();
        for _ in 0..run {
            session.tick(&mut sound);
        }
        if session.watching {
            session.look_at_first();
        }
        for (color, what) in hosting.tell(session, ticks) {
            if let Some(seat) = colors.seat(color) {
                host.say(seat, &what.bytes());
            }
        }
        sound
    }
}

pub struct Online {
    end: End,
    pub invitation: Invitation,
    site: String,
    path: String,
    room: String,
}

/// The room in a page's address, if a friend sent it.
pub fn invited(search: &str) -> Option<String> {
    let rest = search.trim_start_matches('?');
    let room = rest.split('&').find_map(|p| p.strip_prefix("friend="))?;
    let room = room.to_ascii_uppercase();
    gfg_pad::room::is_code(&room).then_some(room)
}

impl Online {
    /// Opens a room on the site at `site`, where this game's page is at `path`, and has `session`
    /// wait in its lobby.
    pub fn open(session: &mut Session, site: &str, path: &str) -> Option<Online> {
        let online = Online::hosting(Host::open_to_all(site)?, site, path)?;
        session.become_host(0);
        session.notes.clear();
        session.wait_in_lobby();
        Some(online)
    }

    fn hosting(host: Host, site: &str, path: &str) -> Option<Online> {
        let room = host.room().to_string();
        Some(Online {
            invitation: Invitation::to(site, path, &room)?,
            end: End::Host(Box::new(Hosts::new(host, Hosting::new(id(), Some(0)), 0))),
            site: site.to_string(),
            path: path.to_string(),
            room,
        })
    }

    /// Joins a friend's room.
    pub fn join(session: &mut Session, site: &str, path: &str, room: &str) -> Option<Online> {
        let pad = Pad::join(site, room)?;
        session.follow_host();
        session.online = Some(1);
        Some(Online {
            invitation: Invitation::to(site, path, room)?,
            end: End::Friend(Box::new(Joins::new(pad, Friend::default()))),
            site: site.to_string(),
            path: path.to_string(),
            room: room.to_string(),
        })
    }

    pub fn is_host(&self) -> bool {
        matches!(self.end, End::Host(..))
    }

    /// Whether others can find the room now.
    pub fn is_open(&self) -> bool {
        match &self.end {
            End::Host(hosts) => hosts.host.state() == State::Open,
            End::Friend(joins) => joins.pad.is_heard(),
        }
    }

    /// What to say in place of the game while there is none to show: a few large words, and why.
    pub fn notice(&self) -> Option<(&'static str, &'static str)> {
        match &self.end {
            End::Host(hosts) => hosts.hosting.count().map(counted),
            End::Friend(joins) => joins.notice(),
        }
    }

    /// Runs a frame of `ticks` ticks. `now` is any clock's seconds.
    pub fn advance(&mut self, session: &mut Session, ticks: u32, now: f64) -> Sound {
        let news = self.change_hands(session, now);
        match &mut self.end {
            End::Host(hosts) => hosts.advance(session, news, ticks, now),
            End::Friend(joins) => joins.advance(session, ticks, now),
        }
    }

    /// The room may be another device's by now, or this one's; and what is new in it if it is.
    fn change_hands(&mut self, session: &mut Session, now: f64) -> Vec<Heard> {
        match &mut self.end {
            End::Host(hosts) => {
                let news = hosts.host.poll(now);
                if hosts.host.state() != State::Taken {
                    return news;
                }
                if hosts.had {
                    // This page was away, and the game went on without it.
                    self.step_back(session);
                } else if let Some(host) = Host::open_another_to_all(&self.site) {
                    // The room this tab once had is somebody else's.
                    if let Some(new) = Online::hosting(host, &self.site, &self.path) {
                        *self = new;
                    }
                }
                Vec::new()
            }
            End::Friend(joins) => {
                let Some((host, news)) = joins.claims(now) else {
                    let lost = joins.missed && joins.pad.state() == State::LetGo;
                    if let Some(pad) = lost.then(|| Pad::join(&self.site, &self.room)).flatten() {
                        joins.back_in(pad);
                    }
                    return Vec::new();
                };
                let own = joins.friend.color().unwrap_or(0);
                let hosting = std::mem::take(&mut joins.friend).take_over(session, id());
                self.end = End::Host(Box::new(Hosts::new(host, hosting, own)));
                news
            }
        }
    }

    /// This device is a friend in the room it was the host of.
    fn step_back(&mut self, session: &mut Session) {
        let Some(pad) = Pad::join(&self.site, &self.room) else {
            return;
        };
        let own = session.online.unwrap_or(0);
        session.follow_host();
        self.end = End::Friend(Box::new(Joins::new(pad, Friend::back(own))));
    }

    /// This device is about to go, or to sleep. If it is the host and somebody follows the game,
    /// they go on with it, and this one is a friend if it ever comes back.
    pub fn leave(&mut self, session: &mut Session) {
        let End::Host(hosts) = &mut self.end else {
            return;
        };
        let heir = hosts.hosting.heir();
        let Some(seat) = heir.and_then(|c| hosts.colors.seat(c)) else {
            return;
        };
        for (color, what) in hosts.hosting.tell(session, 0) {
            if let Some(seat) = hosts.colors.seat(color) {
                hosts.host.say(seat, &what.bytes());
            }
        }
        hosts.host.say(seat, &ToFriend::Heir.bytes());
        self.step_back(session);
    }

    /// A button that is for everyone: the host does it, a friend asks.
    pub fn act(&mut self, session: &mut Session, action: Action, now: f64) {
        match &mut self.end {
            End::Host(hosts) => {
                let own = hosts.colors.own;
                if hosts.hosting.count().is_none() {
                    hosts.hosting.act(session, own, action, now);
                }
            }
            End::Friend(joins) => {
                joins.pad.say(&ToHost::Ask(action).bytes());
            }
        }
    }
}

/// A number no other host is likely to have.
pub(crate) fn id() -> u16 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| (d.as_micros() >> 4) as u16)
}

impl Hosting {
    /// Does what the player of `color` asks, for everyone.
    fn act(&mut self, session: &mut Session, color: usize, action: Action, now: f64) {
        let here = self.colors();
        // While a night is on, what comes next is not for just anyone to say.
        if session.night.as_ref().is_some_and(Night::is_on) {
            if let Action::Mode(mode) = action {
                session.pick_round(color, mode, &here);
            }
            return;
        }
        match action {
            Action::Mode(_) => session.act(action),
            Action::Night => session.start_night(&here, now.to_bits()),
            Action::Go | Action::Restart => {
                session.night = None;
                session.seat(&here);
                session.act(Action::Go);
            }
            Action::Next => {
                if let Some(next) = session.mode.next_level() {
                    session.mode = next;
                    self.act(session, color, Action::Go, now);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_left_behind_is_not_a_player() {
        let mut colors = Colors::default();
        // One friend, by eight links one after another.
        for seat in 0..SEATS {
            let given = colors.give(seat, None, |s| s == seat, |_| false);
            assert!(given.is_some(), "{seat}");
        }
        // Seven who stay fill it, and each keeps their own.
        let mut colors = Colors::default();
        let given: Vec<_> = (0..7)
            .map(|s| colors.give(s, None, |_| true, |_| false))
            .collect();
        assert_eq!(given, (1..8).map(|c| Some((c, false))).collect::<Vec<_>>());
        assert_eq!(colors.give(7, None, |_| true, |_| false), None);
        assert_eq!(colors.give(3, None, |_| true, |_| false), Some((4, true)));
        assert_eq!((colors.seat(4), colors.seat(0)), (Some(3), None));
        // The third player is the host by now: everyone keeps the colour they had, the first host
        // too, and what somebody here has is nobody else's.
        let mut colors = Colors::new(3);
        assert_eq!(
            colors.give(5, Some(6), |_| true, |_| false),
            Some((6, true))
        );
        assert_eq!(
            colors.give(1, Some(6), |_| true, |_| false),
            Some((1, false))
        );
        assert_eq!(
            colors.give(2, Some(3), |_| true, |_| false),
            Some((2, false))
        );
        assert_eq!(
            colors.give(0, Some(0), |_| true, |_| false),
            Some((0, true))
        );
        // Someone new comes to it before a player it has not heard from yet.
        let mut colors = Colors::new(1);
        let plays = |c: usize| c < 3;
        assert_eq!(colors.give(0, None, |_| true, plays), Some((3, false)));
        assert_eq!(colors.give(1, Some(2), |_| true, plays), Some((2, true)));
        // With every other colour taken there is nothing else for them.
        assert_eq!(colors.give(2, None, |_| true, |_| true), Some((4, false)));
    }

    #[test]
    fn a_friends_invitation_is_not_a_controllers() {
        assert_eq!(invited("?friend=abc234").as_deref(), Some("ABC234"));
        assert_eq!(invited("?webgl&friend=ABC234").as_deref(), Some("ABC234"));
        for none in ["", "?pad=ABC234", "?friend=", "?friend=ABC10O"] {
            assert_eq!(invited(none), None, "{none}");
        }
        let there = Invitation::to("https://a.example/", "/play/marbles/", "ABC234").unwrap();
        assert_eq!(there.page, "https://a.example/play/marbles/?friend=ABC234");
        assert_eq!(gfg_pad::invited("?friend=ABC234"), None);
    }
}
