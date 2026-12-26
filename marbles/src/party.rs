//! Playing together on one big screen, every phone in the room a controller: the game's end. It
//! opens a room through gfg-pad, fills in the seats' hands from what the phones say, and tells
//! each phone how its own marble is doing. The phone's end is `controller`.

use gfg_pad::qr::QrCode;
use gfg_pad::{Heard, Host, State, SEATS};
use glam::Vec2;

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
        let mut go = false;
        for news in self.host.poll(now) {
            match news {
                Heard::Here(i) | Heard::Away(i) => {
                    self.phones[i] = Phone {
                        heard: now,
                        ..Phone::default()
                    }
                }
                Heard::Said(i, bytes) => match ToGame::read(&bytes) {
                    Some(ToGame::Hand(push, button)) => {
                        self.phones[i].hand = (push, button);
                        self.phones[i].heard = now;
                    }
                    Some(ToGame::Go) => go = true,
                    None => {}
                },
            }
        }
        let here = self.here();
        session.gather(&here);
        // A race under way is not for one player to start over.
        if go && matches!(session.stage, Stage::Lobby | Stage::Done) {
            self.go(session);
        }
        for seat in &mut session.seats {
            let phone = &self.phones[seat.color];
            seat.away = !here.contains(&seat.color) || now - phone.heard > GONE;
            seat.hand = match now - phone.heard < SILENT {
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

    /// Tells every phone what has changed for it.
    pub fn tell(&mut self, session: &Session, now: f64) {
        for color in self.here() {
            let phone = &mut self.phones[color];
            let who = session.seats.iter().position(|s| s.color == color);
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

fn face(session: &Session, who: Option<usize>) -> Face {
    let stage = session.stage;
    let Some(who) = who else {
        return Face {
            stage,
            ..Face::default()
        };
    };
    let state = session.sim.state(who);
    Face {
        stage,
        playing: true,
        place: session.seats[who].place,
        wound: (session.wound(who) * WIND_LAMPS).floor() / WIND_LAMPS,
        falling: state.falling(),
        running: stage != Stage::Lobby && state.started.is_some() && state.finished.is_none(),
        clock: match stage {
            Stage::Lobby => 0,
            _ => state.clock(),
        },
    }
}
