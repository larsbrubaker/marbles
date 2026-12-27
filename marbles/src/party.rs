//! Playing on a big screen by phone, alone or together, each phone a controller: the game's end. It
//! opens a room through gfg-pad, fills in the seats' hands from what the phones say, and tells
//! each phone how its own marble is doing. The phone's end is `controller`.
//!
//! Friends who are somewhere else can be in it too, each on their own screen: this one is then a
//! game's host with no hands of its own (gfg-net's `hosting`), and everyone has the colour of their seat in
//! the room.

use gfg_net::friend::{ForFriend, ForHost};
use gfg_net::hosting::Hosting;
use gfg_net::online::{self, Invitation};
use gfg_net::words::Has;
use gfg_pad::qr::QrCode;
use gfg_pad::{Heard, Host, State, SEATS};
use glam::Vec2;

use crate::night::{self, Night, Part};
use crate::pitch::team;
use crate::run::{Action, Hit, Seat, Session, Stage, HZ, WIND_LAMPS};
use crate::wire::{self, Face, ToGame, ToPad, Tonight};

/// Seconds without a word from a phone before its hand counts as open: phones say something
/// five times a second even when nothing moves.
const SILENT: f64 = 1.0;
/// Seconds without a word before a race stops waiting for it: a locked or flat phone, whose seat
/// the relay may hold for minutes yet.
const GONE: f64 = 6.0;
/// Seconds between faces when nothing but the clock has changed.
const STILL: f64 = 0.25;
/// Knocks softer than this are not worth a buzz.
const FELT: f32 = 0.12;

pub struct Party {
    host: Host,
    phones: [Phone; SEATS],
    /// When it last listened.
    at: f64,
    /// What a phone's camera reads to join, and the same address to read.
    pub code: QrCode,
    pub page: String,
    /// What a friend somewhere else opens to be in it.
    pub invitation: Invitation,
    hosting: Hosting<Session>,
    /// When it last told friends anything.
    told: f64,
    /// Where the room is.
    site: String,
    path: String,
}

#[derive(Clone, Default)]
struct Phone {
    /// Not a controller, but a friend's own game.
    friend: bool,
    hand: (Vec2, bool),
    /// Which run that hand is for.
    run: u8,
    heard: f64,
    /// What it was last told, and when.
    face: Option<Face>,
    told: f64,
    /// How old the word it last got was, to see when a new one comes up.
    word_age: Option<f32>,
}

impl Party {
    /// Opens a room on the site at `site`, where this game's page is at `path`.
    pub fn open(site: &str, path: &str) -> Option<Party> {
        Party::on(Host::open(site)?, site, path)
    }

    fn on(host: Host, site: &str, path: &str) -> Option<Party> {
        let page = host.page(path);
        Some(Party {
            code: QrCode::encode(&page).ok()?,
            page,
            invitation: Invitation::to(site, path, host.room())?,
            hosting: Hosting::new(online::id(), None),
            told: 0.0,
            site: site.to_string(),
            path: path.to_string(),
            host,
            phones: Default::default(),
            at: 0.0,
        })
    }

    /// Whether phones can join: the room is open.
    pub fn is_open(&self) -> bool {
        self.host.state() == State::Open
    }

    pub fn room(&self) -> &str {
        self.host.room()
    }

    /// The colours of everyone here now, near and far.
    fn here(&self) -> Vec<usize> {
        self.hosting.colors()
    }

    /// The colours of the phones here now.
    fn phones(&self) -> Vec<usize> {
        let phone = |i: &usize| self.host.is_here(*i) && !self.phones[*i].friend;
        (0..SEATS).filter(phone).collect()
    }

    /// Takes in what the phones said. `now` is any clock's seconds.
    pub fn listen(&mut self, session: &mut Session, now: f64) {
        let mut next = false;
        let (mut go, mut mode, mut night) = (false, None, false);
        let mut picks = Vec::new();
        // While a night is on, what comes next is not for just anyone to say.
        let on = session.night.as_ref().is_some_and(Night::is_on);
        let news = self.host.poll(now);
        if self.host.state() == State::Taken {
            // The room this tab once had is somebody else's by now.
            let new = self.host.another();
            if let Some(new) = new.and_then(|h| Party::on(h, &self.site, &self.path)) {
                *self = new;
            }
        }
        for news in news {
            match news {
                Heard::Here(i) | Heard::Away(i) => {
                    self.hosting.went(i);
                    self.phones[i] = Phone {
                        heard: now,
                        ..Phone::default()
                    }
                }
                Heard::Said(i, bytes) => match ToGame::read(&bytes) {
                    Some(ToGame::Hand(push, button, run)) => {
                        self.phones[i].hand = (push, button);
                        self.phones[i].run = run;
                        self.phones[i].heard = now;
                    }
                    Some(ToGame::Mode(m)) if on => picks.push((i, m)),
                    Some(ToGame::Go | ToGame::Next | ToGame::Night) if on => {}
                    Some(ToGame::Night) => night |= session.stage != Stage::Play,
                    Some(ToGame::Go) => {
                        // A game under way is not for just anyone to start over.
                        let who = seat_of(session, i);
                        go |= session.stage != Stage::Play || is_free(session, who);
                    }
                    Some(ToGame::Mode(m)) if session.stage != Stage::Play => mode = Some(m),
                    Some(ToGame::Next) if session.stage == Stage::Done => next = true,
                    Some(ToGame::Mode(_) | ToGame::Next) => {}
                    None => match ForHost::<Session>::read(&bytes) {
                        Some(ForHost::<Session>::Hi(build, had, has))
                            if build == gfg_net::build::<Session>() =>
                        {
                            self.phones[i].friend = true;
                            // What they have may be of a game they were another colour in.
                            let has = if had == Some(i) { has } else { Has::Nothing };
                            self.hosting.came(session, i, has);
                        }
                        Some(ForHost::<Session>::Hi(..)) => {
                            self.phones[i].friend = true;
                            self.host.say(i, &ForFriend::<Session>::Foreign.bytes());
                        }
                        Some(ForHost::<Session>::Hands(hands)) => {
                            self.hosting.heard(session, i, &hands)
                        }
                        Some(ForHost::<Session>::Ask(Action::Mode(m))) if on => picks.push((i, m)),
                        Some(ForHost::<Session>::Ask(what))
                            if !on && session.stage != Stage::Play =>
                        {
                            match what {
                                Action::Mode(m) => mode = Some(m),
                                Action::Night => night = true,
                                Action::Next => next = session.stage == Stage::Done,
                                _ => go = true,
                            }
                        }
                        _ => {}
                    },
                },
            }
        }
        self.hosting.with_phones(&self.phones());
        let friends = (0..SEATS).filter(|i| self.phones[*i].friend);
        session.net.remote = friends.fold(0, |bits, i| bits | 1 << i);
        self.hosting.gather(session);
        let here = self.here();
        // Between games even the one just played is worth picking: it goes back to the lobby.
        let again = session.stage == Stage::Done;
        if let Some(mode) = mode.filter(|m| again || *m != session.mode) {
            session.act(Action::Mode(mode));
        }
        // Whoever's turn it is, is heard over anyone else who spoke at the same moment.
        for (color, mode) in picks {
            session.pick_round(color, mode, &here);
        }
        let dt = (now - self.at).clamp(0.0, 0.1) as f32;
        self.at = now;
        session.night_on(dt, &here);
        if night {
            self.night(session, now);
        } else if next {
            self.next(session);
        } else if go {
            self.go(session);
        }
        for seat in session.seats.iter_mut().filter(|s| !s.bot) {
            let phone = &self.phones[seat.color];
            if phone.friend {
                continue;
            }
            seat.away = !here.contains(&seat.color) || now - phone.heard > GONE;
            let fresh = now - phone.heard < SILENT && phone.run == session.run;
            seat.hand = match fresh {
                true => phone.hand,
                false => (Vec2::ZERO, false),
            };
        }
    }

    /// Begins a party night for everyone here, if they are enough.
    pub fn night(&mut self, session: &mut Session, now: f64) {
        session.start_night(&self.here(), now.to_bits());
    }

    /// Starts a race for everyone here. A night that is over is behind them; one that is not
    /// goes on by itself.
    pub fn go(&mut self, session: &mut Session) {
        let here = self.here();
        if session.night.as_ref().is_some_and(Night::is_on) {
            return;
        }
        session.night = None;
        if !here.is_empty() {
            session.seat(&here);
            session.act(Action::Go);
        }
    }

    /// On to the next level with everyone here, if there is one.
    pub fn next(&mut self, session: &mut Session) {
        if let Some(next) = session
            .mode
            .next_level()
            .filter(|_| !self.here().is_empty())
        {
            session.mode = next;
            self.go(session);
        }
    }

    /// Tells every phone what has changed for it, and friends what happened.
    pub fn tell(&mut self, session: &mut Session, now: f64) {
        let ticks = ((now - self.told) * f64::from(HZ)).round().clamp(1.0, 6.0);
        self.told = now;
        for (color, what) in self.hosting.tell(session, ticks as u32) {
            self.host.say(color, &what.bytes());
        }
        let crowd = self.here().len() >= night::FEWEST;
        for color in self.phones() {
            let phone = &mut self.phones[color];
            let who = session
                .seats
                .iter()
                .position(|s| s.color == color && !s.bot);
            let face = Face {
                crowd,
                night: tonight(session, color),
                ..face(session, who)
            };
            let same = phone.face.is_some_and(|was| {
                Face {
                    clock: face.clock,
                    ..was
                } == face
            });
            if !same || now - phone.told > STILL {
                self.host.say(color, &ToPad::Face(face).bytes());
                phone.face = Some(face);
                phone.told = now;
            }
            let Some(Seat { word, hits, .. }) = who.map(|w| &session.seats[w]) else {
                continue;
            };
            let age = word.as_ref().map(|w| w.age);
            if let (Some(w), Some(age)) = (word, age) {
                if phone.word_age.is_none_or(|was| age < was) {
                    if let Some(w) = wire::word(&w.text) {
                        self.host.say(color, &ToPad::Word(w).bytes());
                    }
                }
            }
            phone.word_age = age;
            for hit in hits {
                if !matches!(hit, Hit::Knock(hard) if *hard < FELT) {
                    self.host.say(color, &ToPad::Hit(*hit).bytes());
                }
            }
        }
    }
}

/// The seat of a phone's player; a bot may have the colour of one that came late.
fn seat_of(session: &Session, color: usize) -> Option<usize> {
    let mut seats = session.seats.iter();
    seats.position(|s| s.color == color && !s.bot)
}

/// Whether the player in this seat, or a phone with none, may start a game while one is on.
fn is_free(session: &Session, who: Option<usize>) -> bool {
    let mut people = session.seats.iter().filter(|s| !s.bot);
    (who.is_some() && session.is_solo()) || people.all(|s| s.away)
}

/// What a party night has for this phone, while one is on.
fn tonight(session: &Session, color: usize) -> Option<Tonight> {
    match session.night.as_ref()?.part {
        Part::Over => None,
        Part::Pick(who, offer) if who == color => Some(Tonight::Pick(offer)),
        _ => Some(Tonight::Wait),
    }
}

fn face(session: &Session, who: Option<usize>) -> Face {
    let stage = session.stage;
    let mode = session.mode;
    let Some(who) = who else {
        return Face {
            stage,
            mode,
            free: is_free(session, None),
            run: session.run,
            ..Face::default()
        };
    };
    let shared = !mode.is_race();
    let state = session.sim.state(who);
    Face {
        stage,
        mode,
        playing: true,
        free: is_free(session, Some(who)),
        run: session.run,
        team: (mode.contest().filter(|_| stage != Stage::Lobby)).map(|_| team(who)),
        score: match (shared, stage) {
            (true, Stage::Play) => session.bout.scores.get(who).copied(),
            _ => None,
        },
        place: session.seats[who].place,
        wound: (session.wound(who) * WIND_LAMPS).floor() / WIND_LAMPS,
        // A gremlin is in hand again.
        falling: state.falling() && state.gremlin.is_none(),
        trick: session.gremlin(who).map(|g| g.trick),
        running: !shared
            && stage != Stage::Lobby
            && state.started.is_some()
            && state.finished.is_none(),
        clock: match stage {
            _ if shared => 0,
            Stage::Lobby => 0,
            _ => state.clock(),
        },
        ..Face::default()
    }
}
