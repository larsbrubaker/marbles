//! Playing on a big screen by phone, alone or together, each phone a controller: the game's end. It
//! opens a room through gfg-pad, fills in the seats' hands from what the phones say, and tells
//! each phone how its own marble is doing. The phone's end is `controller`.

use gfg_pad::qr::QrCode;
use gfg_pad::{Heard, Host, State, SEATS};
use glam::Vec2;

use crate::pitch::team;
use crate::run::{Action, Hit, Seat, Session, Stage, WIND_LAMPS};
use crate::wire::{self, Face, ToGame, ToPad};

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
    /// What a phone's camera reads to join, and the same address to read.
    pub code: QrCode,
    pub page: String,
}

#[derive(Clone, Default)]
struct Phone {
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
        let host = Host::open(site)?;
        let page = host.page(path);
        Some(Party {
            code: QrCode::encode(&page).ok()?,
            page,
            host,
            phones: Default::default(),
        })
    }

    /// Whether phones can join: the room is open.
    pub fn is_open(&self) -> bool {
        self.host.state() == State::Open
    }

    pub fn room(&self) -> &str {
        self.host.room()
    }

    /// The colours of the phones here now.
    fn here(&self) -> Vec<usize> {
        (0..SEATS).filter(|i| self.host.is_here(*i)).collect()
    }

    /// Takes in what the phones said. `now` is any clock's seconds.
    pub fn listen(&mut self, session: &mut Session, now: f64) {
        let mut next = false;
        let (mut go, mut mode) = (false, None);
        for news in self.host.poll(now) {
            match news {
                Heard::Here(i) | Heard::Away(i) => {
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
                    Some(ToGame::Go) => {
                        // A game under way is not for just anyone to start over.
                        let who = seat_of(session, i);
                        go |= session.stage != Stage::Play || is_free(session, who);
                    }
                    Some(ToGame::Mode(m)) if session.stage != Stage::Play => mode = Some(m),
                    Some(ToGame::Next) if session.stage == Stage::Done => next = true,
                    Some(ToGame::Mode(_) | ToGame::Next) => {}
                    None => {}
                },
            }
        }
        let here = self.here();
        session.gather(&here);
        // Between games even the one just played is worth picking: it goes back to the lobby.
        let again = session.stage == Stage::Done;
        if let Some(mode) = mode.filter(|m| again || *m != session.mode) {
            session.act(Action::Mode(mode));
        }
        if next {
            self.next(session);
        } else if go {
            self.go(session);
        }
        for seat in session.seats.iter_mut().filter(|s| !s.bot) {
            let phone = &self.phones[seat.color];
            seat.away = !here.contains(&seat.color) || now - phone.heard > GONE;
            let fresh = now - phone.heard < SILENT && phone.run == session.run;
            seat.hand = match fresh {
                true => phone.hand,
                false => (Vec2::ZERO, false),
            };
        }
        session.end_if_all_in();
    }

    /// Starts a race for everyone here.
    pub fn go(&mut self, session: &mut Session) {
        let here = self.here();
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

    /// Tells every phone what has changed for it.
    pub fn tell(&mut self, session: &Session, now: f64) {
        for color in self.here() {
            let phone = &mut self.phones[color];
            let who = session
                .seats
                .iter()
                .position(|s| s.color == color && !s.bot);
            let face = face(session, who);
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
    }
}
