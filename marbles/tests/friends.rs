//! Friends playing online, each on their own device: the real sessions at every end, with a slow
//! and uneven connection in between that is only a queue. `online` and the relay are tested in
//! `online.rs`.

use std::collections::VecDeque;

use glam::Vec2;
use marbles::friends::{Friend, Hosting, Standing};
use marbles::hill;
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage};
use marbles::turns::{HandsSaid, ToFriend};

/// Messages under way, each with the tick it lands on, never out of order.
#[derive(Default)]
struct Wire {
    under_way: VecDeque<(u32, Vec<u8>)>,
    seed: u32,
}

impl Wire {
    fn send(&mut self, now: u32, bytes: Vec<u8>) {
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

struct Device {
    color: usize,
    friend: Friend,
    shown: Session,
    down: Wire,
    up: Wire,
}

/// The host, 0, and friends of these colours.
struct Game {
    now: u32,
    host: Session,
    hosting: Hosting,
    friends: Vec<Device>,
}

impl Game {
    fn new(colors: &[usize]) -> Game {
        let mut host = Session::new();
        host.online = Some(0);
        host.act(Action::Mode(Mode::Knockout));
        let mut game = Game {
            now: 0,
            host,
            hosting: Hosting::default(),
            friends: Vec::new(),
        };
        for c in colors {
            game.join(*c);
        }
        game.run(60, |_, _| still());
        game
    }

    fn join(&mut self, color: usize) {
        self.hosting.came(color);
        self.friends.push(Device {
            color,
            friend: Friend::default(),
            shown: Session::new(),
            down: Wire {
                seed: color as u32,
                ..Wire::default()
            },
            up: Wire {
                seed: color as u32 + 90,
                ..Wire::default()
            },
        });
    }

    fn play(&mut self, mode: Mode) {
        self.host.act(Action::Mode(mode));
        self.run(40, |_, _| still());
        self.host.act(Action::Go);
    }

    /// Every device a tick at a time; `hand` gives a colour's hand.
    fn run(&mut self, ticks: u32, hand: impl Fn(usize, u32) -> (Vec2, bool)) {
        for _ in 0..ticks {
            self.now += 1;
            let now = self.now;
            for d in &mut self.friends {
                for bytes in d.up.landed(now) {
                    let hands = HandsSaid::read(&bytes).expect("hands");
                    self.hosting.heard(&mut self.host, d.color, &hands);
                }
            }
            self.hosting.gather(&mut self.host);
            let own = self.host.me;
            self.host.seats[own].hand = hand(0, now);
            self.host.step();
            for (color, what) in self.hosting.tell(&mut self.host) {
                if let Some(d) = self.friends.iter_mut().find(|d| d.color == color) {
                    d.down.send(now, what.bytes());
                }
            }
            for d in &mut self.friends {
                for bytes in d.down.landed(now) {
                    let what = ToFriend::read(&bytes).expect("news");
                    d.friend.told(&mut d.shown, what);
                }
                if let Some(own) = d.shown.seats.get_mut(d.shown.me) {
                    own.hand = hand(d.color, now);
                }
                d.friend.run_on(&mut d.shown, 1);
                for hands in d.friend.say(&d.shown) {
                    d.up.send(now, hands.bytes());
                }
            }
        }
    }

    fn all_along(&self) -> bool {
        let playing = |d: &Device| d.friend.standing == Standing::Playing;
        self.friends.iter().all(playing)
    }
}

fn still() -> (Vec2, bool) {
    (Vec2::ZERO, false)
}

/// Somebody who changes their mind three times a second.
fn wild(color: usize, now: u32) -> (Vec2, bool) {
    let n = (now / 20 + color as u32 * 977).wrapping_mul(2_654_435_761);
    let axis = |shift: u32| ((n >> shift) & 0xFF) as f32 / 127.5 - 1.0;
    (
        Vec2::new(axis(24), axis(16)).clamp_length_max(1.0),
        n >> 13 & 3 == 0,
    )
}

#[test]
fn every_device_plays_the_same_game_whatever_it_is() {
    let mut game = Game::new(&[1, 4]);
    let hills = (0..hill::many()).map(|n| Mode::Big(n as u16));
    let more = [Mode::Level(0), Mode::Level(39), Mode::Tether(1)];
    for mode in Mode::ALL.into_iter().chain(more).chain(hills) {
        game.play(mode);
        for _ in 0..12 {
            game.run(100, wild);
            // Each second the host's world is checked against theirs: one that differed waits.
            assert!(game.all_along(), "{mode:?}: a device went its own way");
        }
        for d in &game.friends {
            let (theirs, ours) = (&d.shown.bout.scores, &game.host.bout.scores);
            assert_eq!(theirs.len(), ours.len(), "{mode:?}");
            assert_eq!(d.shown.seats.len(), game.host.seats.len(), "{mode:?}");
            assert_eq!(d.shown.seats[d.shown.me].color, d.color);
        }
    }
}

#[test]
fn a_friends_marble_answers_at_once_and_goes_where_it_was_shown_to() {
    let mut game = Game::new(&[1]);
    game.play(Mode::default());
    game.run(200, |_, _| still());
    let at = |s: &Session, color: usize| {
        let who = s.seats.iter().position(|s| s.color == color).unwrap();
        s.marble(who).at
    };
    let from = at(&game.friends[0].shown, 1);
    let push = |color: usize, _| match color {
        1 => (Vec2::new(0.0, 0.6), false),
        _ => still(),
    };
    game.run(8, push);
    let shown = at(&game.friends[0].shown, 1);
    assert!(
        shown.distance(from) > 0.02,
        "it waited for the host: {shown} from {from}"
    );
    // The picture never jumps while nobody else is in the way.
    let mut last = shown;
    for _ in 0..80 {
        game.run(1, push);
        let now = at(&game.friends[0].shown, 1);
        assert!(now.distance(last) < 0.16, "{last} to {now}");
        last = now;
    }
    game.run(150, |_, _| (Vec2::ZERO, true));
    let (host, shown) = (at(&game.host, 1), at(&game.friends[0].shown, 1));
    assert!(host.distance(shown) < 0.05, "{host} is not {shown}");
}

#[test]
fn whoever_goes_is_not_waited_for_and_comes_back_for_the_next_game() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::default());
    game.run(300, wild);
    game.hosting.went(2);
    let gone = game.friends.remove(1);
    game.run(60, wild);
    let who = game.host.seats.iter().position(|s| s.color == 2).unwrap();
    assert!(game.host.seats[who].away);
    // Back in the middle of it: this one is lost to them.
    game.join(gone.color);
    game.run(60, wild);
    assert_eq!(game.friends[1].friend.standing, Standing::Waiting);
    assert_eq!(game.friends[0].friend.standing, Standing::Playing);
    game.play(Mode::Paint);
    game.run(300, wild);
    assert!(game.all_along());
    assert_eq!(game.friends[1].shown.stage, Stage::Play);
    assert_eq!(game.friends[1].shown.mode, Mode::Paint);
}

#[test]
fn a_silent_host_stops_the_picture_and_a_ninth_player_is_told() {
    let mut game = Game::new(&[1]);
    game.play(Mode::default());
    game.run(250, |_, _| still());
    let d = &mut game.friends[0];
    for _ in 0..100 {
        d.friend.run_on(&mut d.shown, 1);
    }
    assert!(d.friend.is_stuck());
    game.hosting.came(8);
    let told = game.hosting.tell(&mut game.host);
    assert!(told.contains(&(8, ToFriend::Full)));
}
