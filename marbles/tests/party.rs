//! A big screen and its phones, through a relay: the real `State` at both ends and gfg-pad's real
//! sockets. The relay here is the least that speaks the site's frames (Docs/PLATFORM.md, section
//! 5b, in GreatFriendsGames), on this machine; the site has its own tests of the real one.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use agg_gui::event::Key;
use marbles::controller::Controller;
use marbles::course::Map;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::night::Part;
use marbles::run::{Action, Session, Stage};
use marbles::view::{Shared, Site, State};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::{Error, Message, WebSocket};

enum To {
    Came(Option<usize>, Sender<Vec<u8>>),
    Frame(Option<usize>, Vec<u8>),
    Left(Option<usize>),
}

/// Starts the relay and gives its address. None is the game, Some a phone's seat.
fn relay() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let (tell, told) = channel();
    thread::spawn(move || room(&told));
    thread::spawn(move || {
        let mut seats = 0;
        for stream in listener.incoming().flatten() {
            let mut address = String::new();
            #[allow(clippy::result_large_err)] // tungstenite's own signature
            let look = |r: &Request, response: Response| {
                address = r.uri().to_string();
                Ok(response)
            };
            let socket = tungstenite::accept_hdr(stream, look).unwrap();
            let who = address.contains("role=pad").then(|| {
                seats += 1;
                seats - 1
            });
            let tell = tell.clone();
            thread::spawn(move || end(socket, who, &tell));
        }
    });
    site
}

fn room(told: &Receiver<To>) {
    let mut ends: HashMap<Option<usize>, Sender<Vec<u8>>> = HashMap::new();
    for news in told {
        let say = |to: Option<usize>, frame: Vec<u8>| {
            if let Some(end) = ends.get(&to) {
                let _ = end.send(frame);
            }
        };
        match news {
            To::Came(who, end) => {
                if let Some(seat) = who {
                    let _ = end.send(vec![1, seat as u8, u8::from(ends.contains_key(&None))]);
                    say(None, vec![1, seat as u8]);
                } else {
                    for seat in ends.keys().flatten() {
                        let _ = end.send(vec![1, *seat as u8]);
                        say(Some(*seat), vec![2, 1]);
                    }
                }
                ends.insert(who, end);
            }
            To::Frame(Some(seat), f) => say(None, [&[0, seat as u8], &f[1..]].concat()),
            To::Frame(None, f) if f[0] == 0 => {
                say(Some(usize::from(f[1])), [&[0], &f[2..]].concat());
            }
            To::Frame(None, _) => {}
            To::Left(who) => {
                ends.remove(&who);
                if let Some(seat) = who {
                    if let Some(end) = ends.get(&None) {
                        let _ = end.send(vec![2, seat as u8]);
                    }
                }
            }
        }
    }
}

fn end(mut socket: WebSocket<TcpStream>, who: Option<usize>, tell: &Sender<To>) {
    let (out, to_send) = channel();
    let turn = Some(Duration::from_millis(1));
    socket.get_ref().set_read_timeout(turn).unwrap();
    tell.send(To::Came(who, out)).unwrap();
    loop {
        for f in to_send.try_iter() {
            let _ = socket.send(Message::binary(f));
        }
        match socket.read() {
            Ok(Message::Binary(b)) => tell.send(To::Frame(who, b.to_vec())).unwrap(),
            Ok(Message::Text(_)) => socket.send(Message::text("pong")).unwrap(),
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = tell.send(To::Left(who));
}

struct Table {
    tv: Shared,
    phones: Vec<Shared>,
}

impl Table {
    /// Frames for everyone until `done`, at this machine's own pace.
    fn until(&self, what: &str, mut done: impl FnMut(&Table) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed().as_secs() < 20, "never happened: {what}");
            self.tv.borrow_mut().advance(1.0 / 60.0);
            for p in &self.phones {
                p.borrow_mut().advance(1.0 / 60.0);
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn join(&mut self, site: &str) {
        let phone = State::share();
        let room = self.tv.borrow().room().unwrap().to_string();
        let mut c = Controller::join(site, &room).unwrap();
        c.act(Action::Pick(Steer::Swipe));
        phone.borrow_mut().controller = Some(c);
        self.phones.push(phone);
    }
}

fn colors(tv: &Shared) -> Vec<usize> {
    let tv = tv.borrow();
    tv.session.seats.iter().map(|s| s.color).collect()
}

/// A big screen with its lobby open, and no phones yet.
fn table() -> (Table, String) {
    let site = relay();
    let tv = State::share();
    tv.borrow_mut().invite(Site {
        origin: site.clone(),
        path: "/play/marbles/".into(),
    });
    tv.borrow_mut().act(Action::Together);
    let table = Table {
        tv,
        phones: Vec::new(),
    };
    (table, site)
}

fn act(t: &Table, phone: usize, action: Action) {
    let mut p = t.phones[phone].borrow_mut();
    p.controller.as_mut().unwrap().act(action);
}

#[test]
fn phones_join_steer_their_own_marbles_and_may_leave() {
    let (mut table, site) = table();
    let tv = table.tv.clone();
    assert!(colors(&tv).is_empty());
    table.join(&site);
    table.until("the first phone", |t| colors(&t.tv) == [0]);

    // It rolls in the lobby, and stays where it is when another comes.
    let up = |p: &Shared, down| p.borrow_mut().hands().key(&Key::ArrowUp, down);
    up(&table.phones[0], true);
    let moved = |t: &Table| t.tv.borrow().session.sim.velocity(0).x > 1.0;
    table.until("a push from a phone", moved);
    up(&table.phones[0], false);
    let at = tv.borrow().session.sim.marble(0).at;
    table.join(&site);
    table.until("the second phone", |t| colors(&t.tv) == [0, 1]);
    assert!(tv.borrow().session.sim.marble(0).at.distance(at) < 1.0);

    // Any phone starts the race; nobody moves before GO, and then only who pushes.
    act(&table, 1, Action::Go);
    table.until("the race", |t| t.tv.borrow().session.stage == Stage::Play);
    up(&table.phones[1], true);
    table.until("the second phone's push", |t| {
        t.tv.borrow().session.sim.velocity(1).x > 1.0
    });
    assert!(tv.borrow().session.sim.velocity(0).length() < 0.2);
    // One clock for all: whoever hangs back at the line is losing time.
    let started = |i| tv.borrow().session.sim.state(i).started;
    assert!(started(0).is_some() && started(0) == started(1));
    table.until("its clock on the phone", |t| {
        let p = t.phones[1].borrow();
        p.controller.as_ref().unwrap().shown().clock.unwrap_or(0) > 20
    });

    // A race under way cannot be started over from a phone. A phone that goes lets go of its
    // marble, which stays; and when the rest are in, the race is over.
    act(&table, 0, Action::Go);
    table.phones.pop();
    table.until("the second phone gone", |t| {
        let tv = t.tv.borrow();
        tv.session.seats[1].away && tv.session.seats[1].hand.0.length() == 0.0
    });
    assert_eq!(tv.borrow().session.stage, Stage::Play);
    assert!(tv.borrow().session.sim.state(1).started.is_some());
    assert_eq!(colors(&tv), [0, 1]);
    let ring = Map::Timber.course().ring;
    let v = -glam::Vec3::Y * 3.0;
    tv.borrow_mut().session.place(0, ring - v * 0.3, v);
    table.until("the end", |t| t.tv.borrow().session.stage == Stage::Done);
    table.until("the first phone told it won", |t| {
        let p = t.phones[0].borrow();
        p.controller.as_ref().unwrap().shown().place == Some(0)
    });

    // The next race is for whoever is here.
    act(&table, 0, Action::Go);
    table.until("the next race", |t| {
        t.tv.borrow().session.stage == Stage::Play && colors(&t.tv) == [0]
    });
}

#[test]
fn one_phone_plays_alone_and_may_start_over_or_change_the_game() {
    let (mut table, site) = table();
    let tv = table.tv.clone();
    let up = |p: &Shared, down| p.borrow_mut().hands().key(&Key::ArrowUp, down);
    let stage = |t: &Table| t.tv.borrow().session.stage;
    table.join(&site);
    table.until("the phone", |t| colors(&t.tv) == [0]);

    // Alone there is no count: the clock waits for the first push, as it does without a phone.
    act(&table, 0, Action::Go);
    table.until("the run", |t| stage(t) == Stage::Play);
    assert!(tv.borrow().session.seats[0].word.is_none());
    assert!(tv.borrow().session.sim.state(0).started.is_none());
    up(&table.phones[0], true);
    let running = |t: &Table| t.tv.borrow().session.sim.state(0).clock() > 30;
    table.until("the clock", running);
    up(&table.phones[0], false);

    // It may start over in the middle, and what it was doing then is not carried into the new run.
    let controller = |t: &Table, held| {
        let mut p = t.phones[0].borrow_mut();
        p.controller.as_mut().unwrap().held = held;
    };
    controller(&table, Some((glam::Vec2::X, false)));
    table.until("a hard push", |t| {
        t.tv.borrow().session.seats[0].hand.0.x > 0.9
    });
    let run = tv.borrow().session.run;
    act(&table, 0, Action::Go);
    controller(&table, None);
    table.until("the run again", |t| t.tv.borrow().session.run != run);
    for _ in 0..40 {
        table.until("a frame", {
            let mut n = 0;
            move |_| {
                n += 1;
                n > 1
            }
        });
        assert!(tv.borrow().session.sim.state(0).started.is_none());
    }
    up(&table.phones[0], true);
    table.until("the clock again", running);
    up(&table.phones[0], false);
    let v = -glam::Vec3::Y * 3.0;
    let ring = Map::Timber.course().ring;
    tv.borrow_mut().session.place(0, ring - v * 0.3, v);
    table.until("the finish", |t| stage(t) == Stage::Done);
    let tally = tv.borrow().session.own_tally();
    assert_eq!((tally.runs, tally.finishes), (2, 1));
    assert!(tally.best.is_some_and(|b| b > 30));
    table.until("its time on the phone, and no place", |t| {
        let p = t.phones[0].borrow();
        let shown = p.controller.as_ref().unwrap().shown();
        shown.place.is_none() && shown.clock.is_some_and(|c| Some(c) == tally.best)
    });

    // The same course again, from the phone, goes back to the lobby as it does on the big screen.
    act(&table, 0, Action::Mode(Mode::default()));
    table.until("the lobby again", |t| stage(t) == Stage::Lobby);

    // A level, and from its finish on to the next one without going round by the menu.
    act(&table, 0, Action::Mode(Mode::Level(0)));
    table.until("the level", |t| {
        t.tv.borrow().session.mode == Mode::Level(0)
    });
    act(&table, 0, Action::Go);
    table.until("the level begun", |t| stage(t) == Stage::Play);
    let ring = Mode::Level(0).course().unwrap().ring;
    tv.borrow_mut().session.place(0, ring - v * 0.3, v);
    table.until("a way on", |t| {
        let p = t.phones[0].borrow();
        let buttons = p
            .controller
            .as_ref()
            .unwrap()
            .buttons(glam::Vec2::new(390.0, 780.0));
        buttons.iter().any(|b| b.action == Action::Next)
    });
    act(&table, 0, Action::Next);
    table.until("the next level", |t| {
        t.tv.borrow().session.mode == Mode::Level(1) && stage(t) == Stage::Play
    });
    let ring = Mode::Level(1).course().unwrap().ring;
    tv.borrow_mut().session.place(0, ring - v * 0.3, v);
    table.until("its finish", |t| stage(t) == Stage::Done);

    // The other game, from the phone; alone it has bots, and the phone shows the points.
    act(&table, 0, Action::Mode(Mode::Knockout));
    table.until("the other game", |t| {
        t.tv.borrow().session.mode == Mode::Knockout && stage(t) == Stage::Lobby
    });
    act(&table, 0, Action::Go);
    table.until("the match", |t| stage(t) == Stage::Play);
    let bots = |t: &Shared| {
        let t = t.borrow();
        t.session.seats.iter().map(|s| s.bot).collect::<Vec<_>>()
    };
    assert_eq!(bots(&tv), [false, true, true, true]);
    table.until("points on the phone", |t| {
        let p = t.phones[0].borrow();
        p.controller.as_ref().unwrap().shown().score.is_some()
    });

    // Someone who comes now, in a bot's colour, neither steers that bot nor stops the match.
    table.join(&site);
    act(&table, 1, Action::Go);
    act(&table, 1, Action::Mode(Mode::default()));
    let start = tv.borrow().session.sim.state(0).tick;
    table.until("a while of it", |t| {
        t.tv.borrow().session.sim.state(0).tick > start + 90
    });
    assert_eq!(bots(&tv), [false, true, true, true]);
    {
        let p = table.phones[1].borrow();
        assert_eq!(p.controller.as_ref().unwrap().shown().score, None);
    }

    // Once the player has gone, whoever is left may start a game of their own.
    table.phones.remove(0);
    table.until("the player gone", |t| t.tv.borrow().session.seats[0].away);
    act(&table, 0, Action::Go);
    table.until("the other's match", |t| colors(&t.tv)[0] == 1);
    assert_eq!(bots(&tv), [false, true, true, true]);
}

#[test]
fn a_party_night_is_begun_by_any_phone_and_picked_by_the_last() {
    let (mut table, site) = table();
    let night = |t: &Table| t.tv.borrow().session.night.as_ref().map(|n| n.part);
    let offers = |t: &Table, phone: usize, what: Action| {
        let p = t.phones[phone].borrow();
        let c = p.controller.as_ref().unwrap();
        let buttons = c.buttons(glam::Vec2::new(390.0, 780.0));
        buttons.iter().any(|b| b.action == what)
    };
    table.join(&site);
    table.until("the first phone", |t| offers(t, 0, Action::Go));
    assert!(!offers(&table, 0, Action::Night), "one is not a party");
    table.join(&site);
    table.until("a night on offer", |t| offers(t, 1, Action::Night));
    act(&table, 1, Action::Night);
    table.until("the first card", |t| night(t) == Some(Part::Card));
    // From here the night runs itself: no phone may start or change anything.
    table.until("nothing to press", |t| !offers(t, 0, Action::Go));
    act(&table, 0, Action::Go);
    act(&table, 0, Action::Mode(Mode::Level(0)));
    table.until("the first round", |t| {
        night(t) == Some(Part::Round) && t.tv.borrow().session.stage == Stage::Play
    });
    {
        let mut tv = table.tv.borrow_mut();
        for (i, seat) in tv.session.seats.iter_mut().enumerate() {
            seat.place = Some(i);
        }
        tv.session.stage = Stage::Done;
        tv.session.stage_age = 60.0;
    }
    table.until("a pick", |t| matches!(night(t), Some(Part::Pick(..))));
    let Some(Part::Pick(who, offer)) = night(&table) else {
        unreachable!()
    };
    assert_eq!(who, 1);
    table.until("its board", |t| offers(t, 1, Action::Mode(offer[2])));
    assert!(!offers(&table, 0, Action::Mode(offer[2])));
    act(&table, 0, Action::Mode(offer[0]));
    act(&table, 1, Action::Mode(offer[2]));
    table.until("the second card", |t| night(t) == Some(Part::Card));
    assert_eq!(table.tv.borrow().session.mode, offer[2]);
    table.until("the board gone", |t| !offers(t, 1, Action::Mode(offer[2])));
}

#[test]
fn everyone_who_joins_a_lobby_has_room() {
    for mode in Mode::ALL {
        let mut s = Session::new();
        s.act(Action::Mode(mode));
        s.act(Action::Together);
        for many in 1..=8 {
            s.gather(&(0..many).collect::<Vec<_>>());
            for i in 0..many {
                for k in 0..i {
                    let apart = s.sim.marble(i).at.distance(s.sim.marble(k).at);
                    assert!(apart > 0.75, "{mode:?}: {k} and {i} of {many}: {apart}");
                }
            }
        }
    }
}

#[test]
fn only_a_screen_phones_can_join_offers_them() {
    let state = State::share();
    let offered = |state: &Shared| state.borrow().offers(Action::Together);
    // A phone's own menu.
    assert!(!offered(&state));
    state.borrow_mut().invite(Site {
        origin: "https://site".into(),
        path: "/play/marbles/".into(),
    });
    assert!(offered(&state));
}
