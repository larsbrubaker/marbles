//! Friends' devices for tests: the real sessions at every end, with a slow and uneven connection in
//! between that is only a queue.
#![allow(dead_code)] // each test file uses its own share of it

use std::collections::VecDeque;

use glam::Vec2;
use marbles::friends::{Friend, Standing};
use marbles::hosting::Hosting;
use marbles::mode::Mode;
use marbles::run::{Action, Session, HZ};
use marbles::turns::{ToFriend, ToHost};

/// Messages under way, each with the tick it lands on, never out of order.
#[derive(Default)]
pub struct Wire {
    under_way: VecDeque<(u32, Vec<u8>)>,
    seed: u32,
    /// Everything sent meanwhile is lost.
    pub dead: bool,
}

impl Wire {
    fn send(&mut self, now: u32, bytes: Vec<u8>) {
        if self.dead {
            return;
        }
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        // 50 to 130 ms, and now and then a third of a second.
        let late = 3
            + (self.seed >> 24) % 6
            + if (self.seed >> 16).is_multiple_of(50) {
                20
            } else {
                0
            };
        let last = self.under_way.back().map_or(0, |(at, _)| *at);
        self.under_way.push_back((last.max(now + late), bytes));
    }

    fn landed(&mut self, now: u32) -> Vec<Vec<u8>> {
        let n = self
            .under_way
            .iter()
            .take_while(|(at, _)| *at <= now)
            .count();
        self.under_way.drain(..n).map(|(_, b)| b).collect()
    }
}

pub struct Device {
    pub color: usize,
    pub friend: Friend,
    pub shown: Session,
    pub down: Wire,
    pub up: Wire,
    asked: u32,
    /// Whether they have answered the new host.
    told_host: bool,
    /// Their phone is locked.
    pub asleep: bool,
}

/// The host, 0 at first, and friends.
pub struct Game {
    pub now: u32,
    pub host: Session,
    pub hosting: Hosting,
    pub friends: Vec<Device>,
    /// Messages sent.
    pub told: usize,
}

impl Game {
    pub fn new(colors: &[usize]) -> Game {
        let mut host = Session::new();
        host.online = Some(0);
        host.told = true;
        host.remote = !1;
        host.act(Action::Mode(Mode::Knockout));
        let mut game = Game {
            now: 0,
            host,
            hosting: Hosting::new(1, Some(0)),
            friends: Vec::new(),
            told: 0,
        };
        for c in colors {
            game.join(*c);
        }
        game.run(140, |_, _| still());
        game
    }

    pub fn join(&mut self, color: usize) {
        self.friends.push(Device {
            color,
            friend: Friend::back(color),
            shown: Session::new(),
            down: Wire {
                seed: color as u32,
                ..Wire::default()
            },
            up: Wire {
                seed: color as u32 + 90,
                ..Wire::default()
            },
            asked: 0,
            told_host: false,
            asleep: false,
        });
    }

    pub fn play(&mut self, mode: Mode) {
        self.host.act(Action::Mode(mode));
        self.run(40, |_, _| still());
        self.host.act(Action::Go);
    }

    /// Every device a tick at a time; `hand` gives a colour's hand.
    pub fn run(&mut self, ticks: u32, hand: impl Fn(usize, u32) -> (Vec2, bool)) {
        for _ in 0..ticks {
            self.now += 1;
            let now = self.now;
            for d in &mut self.friends {
                for bytes in d.up.landed(now) {
                    match ToHost::read(&bytes).expect("a friend's") {
                        ToHost::Hands(h) => self.hosting.heard(&mut self.host, d.color, &h),
                        ToHost::Ticks { run, from, turns } => {
                            self.hosting.given(&mut self.host, run, from, turns);
                        }
                        ToHost::Hi(_, _, has) => self.hosting.came(&mut self.host, d.color, has),
                        ToHost::Ask(_) => {}
                    }
                }
            }
            let runs = self.hosting.may_run(&self.host, 1) == 1;
            if self.hosting.count().is_none() {
                self.hosting.gather(&mut self.host);
                let here = self.hosting.colors();
                self.host.night_on(1.0 / HZ as f32, &here);
            }
            if runs {
                let own = self.host.me;
                let color = self.host.online.unwrap();
                if !self.host.watching {
                    self.host.seats[own].hand = hand(color, now);
                }
                self.host.step();
            }
            for (color, what) in self.hosting.tell(&mut self.host, 1) {
                self.told += 1;
                if let Some(d) = self.friends.iter_mut().find(|d| d.color == color) {
                    d.down.send(now, what.bytes());
                }
            }
            for d in self.friends.iter_mut().filter(|d| !d.asleep) {
                for bytes in d.down.landed(now) {
                    let what = ToFriend::read(&bytes).expect("news");
                    d.friend.told(&mut d.shown, what);
                }
                let me = d.shown.me;
                if let Some(own) = d.shown.seats.get_mut(me).filter(|s| s.color == d.color) {
                    own.hand = hand(d.color, now);
                }
                d.friend.run_on(&mut d.shown, 1);
                let wait = if d.friend.is_missing() {
                    HZ
                } else {
                    HZ * 5 / 2
                };
                let due = now - d.asked > wait || d.friend.has_moved() && !d.told_host;
                if let Some(has) = d.friend.wants().filter(|_| due) {
                    d.told_host = d.friend.has_moved();
                    d.asked = now;
                    d.friend.asked();
                    d.up.send(now, ToHost::Hi(0, Some(d.color), has).bytes());
                }
                for what in d.friend.say(&d.shown) {
                    d.up.send(now, what.bytes());
                }
            }
        }
    }

    /// The host is gone, with everything still on its way to and from it that has not come by
    /// `late` more ticks, and the friend of this colour goes on in its place.
    pub fn go_on_with(&mut self, color: usize, late: u32) {
        let until = self.now + late;
        let i = self.friends.iter().position(|d| d.color == color).unwrap();
        for d in &mut self.friends {
            for bytes in d.down.landed(until) {
                d.friend
                    .told(&mut d.shown, ToFriend::read(&bytes).expect("news"));
            }
            // The relay had sent on all it was ever given, or nothing more comes.
            d.down.under_way.clear();
            d.up.under_way.clear();
        }
        let mut next = self.friends.remove(i);
        self.hosting = next.friend.take_over(&mut next.shown, 2);
        self.host = next.shown;
        for d in &mut self.friends {
            let hello = self.hosting.is_new().expect("a new host");
            d.down.send(self.now, hello.bytes());
            d.told_host = false;
        }
    }

    pub fn all_along(&self) -> bool {
        let playing = |d: &Device| d.friend.standing == Standing::Playing;
        self.friends.iter().all(playing)
    }
}

pub fn still() -> (Vec2, bool) {
    (Vec2::ZERO, false)
}

/// Somebody who changes their mind three times a second.
pub fn wild(color: usize, now: u32) -> (Vec2, bool) {
    let n = (now / 20 + color as u32 * 977).wrapping_mul(2_654_435_761);
    let axis = |shift: u32| ((n >> shift) & 0xFF) as f32 / 127.5 - 1.0;
    (
        Vec2::new(axis(24), axis(16)).clamp_length_max(1.0),
        n >> 13 & 3 == 0,
    )
}
