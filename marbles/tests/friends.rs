//! Friends playing online, each on their own device: the real sessions at every end, with a slow
//! and uneven connection in between that is only a queue. `online` and the relay are tested in
//! `online.rs`.

use std::collections::VecDeque;

use glam::Vec2;
use marbles::friends::{Friend, Has, Hosting, Standing};
use marbles::hill;
use marbles::mode::Mode;
use marbles::pitch::Contest;
use marbles::run::{Action, Session, Stage, HZ};
use marbles::turns::{ToFriend, ToHost};

/// Messages under way, each with the tick it lands on, never out of order.
#[derive(Default)]
struct Wire {
    under_way: VecDeque<(u32, Vec<u8>)>,
    seed: u32,
    /// Everything sent meanwhile is lost.
    dead: bool,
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

struct Device {
    color: usize,
    friend: Friend,
    shown: Session,
    down: Wire,
    up: Wire,
    asked: u32,
    /// Their phone is locked.
    asleep: bool,
}

/// The host, 0, and friends of these colours.
struct Game {
    now: u32,
    host: Session,
    hosting: Hosting,
    friends: Vec<Device>,
    /// Messages sent.
    told: usize,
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
            told: 0,
        };
        for c in colors {
            game.join(*c);
        }
        game.run(140, |_, _| still());
        game
    }

    fn join(&mut self, color: usize) {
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
            asked: 0,
            asleep: false,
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
                    match ToHost::read(&bytes).expect("a friend's") {
                        ToHost::Hands(h) => self.hosting.heard(&mut self.host, d.color, &h),
                        ToHost::Hi(_, has) => self.hosting.came(&mut self.host, d.color, has),
                        ToHost::Ask(_) => {}
                    }
                }
            }
            self.hosting.gather(&mut self.host);
            let own = self.host.me;
            self.host.seats[own].hand = hand(0, now);
            self.host.step();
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
                if let Some(own) = d.shown.seats.get_mut(d.shown.me) {
                    own.hand = hand(d.color, now);
                }
                d.friend.run_on(&mut d.shown, 1);
                let wait = if d.friend.is_missing() {
                    HZ
                } else {
                    HZ * 5 / 2
                };
                if let Some(has) = d.friend.wants().filter(|_| now - d.asked > wait) {
                    d.asked = now;
                    d.friend.asked();
                    d.up.send(now, ToHost::Hi(0, has).bytes());
                }
                for hands in d.friend.say(&d.shown) {
                    d.up.send(now, ToHost::Hands(hands).bytes());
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

fn tick(s: &Session) -> u32 {
    s.sim.state(0).tick
}

fn seat(s: &Session, color: usize) -> usize {
    s.seats.iter().position(|s| s.color == color).unwrap()
}

#[test]
fn whoever_goes_is_not_waited_for_and_comes_back_into_the_same_game() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::default());
    game.run(300, wild);
    game.hosting.went(2);
    let gone = game.friends.remove(1);
    game.run(60, wild);
    let who = seat(&game.host, 2);
    assert!(game.host.seats[who].away);
    // They load the page again, and catch up with what they missed.
    game.join(gone.color);
    game.run(200, wild);
    assert!(game.all_along() && !game.host.seats[who].away);
    let far = |g: &Game| {
        let (a, b) = (&g.host, &g.friends[1].shown);
        tick(a).abs_diff(tick(b))
    };
    assert!(far(&game) < 40, "{} ticks apart", far(&game));
    // Someone new plays from the next one on.
    game.join(5);
    game.run(200, wild);
    assert_eq!(game.friends[2].friend.standing, Standing::Waiting);
    game.play(Mode::Paint);
    game.run(300, wild);
    assert!(game.all_along());
    for d in &game.friends {
        assert_eq!((d.shown.stage, d.shown.mode), (Stage::Play, Mode::Paint));
    }
}

#[test]
fn a_silent_host_stops_the_picture() {
    let mut game = Game::new(&[1]);
    game.play(Mode::default());
    game.run(250, |_, _| still());
    let d = &mut game.friends[0];
    for _ in 0..100 {
        d.friend.run_on(&mut d.shown, 1);
    }
    assert!(d.friend.is_stuck());
    assert!(matches!(d.friend.wants(), Some(Has::Ticks { .. })));
}

#[test]
fn everyone_sees_how_a_match_ended_and_goes_on_seeing_it() {
    let teams = [Contest::Heist, Contest::Football].map(Mode::Team);
    let modes = [Mode::Knockout, Mode::Fuse, Mode::Paint];
    for mode in modes.into_iter().chain(teams) {
        for idle in 0..3 {
            let mut game = Game::new(&[1, 3]);
            game.run(idle, wild);
            game.play(mode);
            let mut ticks = 0;
            while game.host.stage != Stage::Done {
                game.run(1, wild);
                ticks += 1;
                assert!(ticks < HZ * 600, "{mode:?} never ends");
            }
            game.run(HZ * 2, wild);
            for d in &game.friends {
                assert_eq!(d.shown.stage, Stage::Done, "{mode:?}");
                assert_eq!(d.shown.bout.scores, game.host.bout.scores, "{mode:?}");
                assert!(!d.friend.is_stuck() && d.friend.standing == Standing::Playing);
            }
        }
    }
}

#[test]
fn what_is_lost_on_the_way_is_only_late() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::Knockout);
    game.run(200, wild);
    for (down, up) in [(true, false), (false, true), (true, true)] {
        for ticks in [2, 30, 200] {
            (game.friends[0].down.dead, game.friends[0].up.dead) = (down, up);
            game.run(ticks, wild);
            (game.friends[0].down.dead, game.friends[0].up.dead) = (false, false);
            game.run(HZ * 3, wild);
            let d = &game.friends[0];
            let what = format!("{ticks} ticks, down {down}, up {up}");
            assert!(game.all_along() && !d.friend.is_stuck(), "{what}");
            assert!(tick(&d.shown).abs_diff(tick(&game.host)) < 40, "{what}");
        }
    }
    // And they are the same game still, to the last bit.
    game.run(HZ * 3, |_, _| still());
    assert!(game.all_along());
}

#[test]
fn a_host_who_was_away_goes_on_with_the_same_game() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::default());
    game.run(300, wild);
    // Its connection went, and is back: the relay says nothing of it to the friends.
    game.hosting.went(1);
    game.hosting.went(2);
    let run = game.host.run;
    game.run(HZ * 4, wild);
    assert!(game.all_along() && game.host.run == run);
    assert!(game.host.seats.iter().all(|s| !s.away));
    assert!(game.friends.iter().all(|d| !d.friend.is_stuck()));
}

#[test]
fn a_locked_phone_lets_go_and_nobody_waits_for_it() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::default());
    game.run(250, |_, _| still());
    let push = |c: usize, _| (Vec2::new(0.3 * f32::from(c == 1), 0.0), false);
    game.run(30, push);
    game.friends[0].asleep = true;
    game.run(HZ * 2, |_, _| still());
    let who = seat(&game.host, 1);
    let before = game.host.sim.marble(who).at;
    game.run(HZ * 2, |_, _| still());
    let went = game.host.sim.marble(who).at.distance(before);
    assert!(
        went < 0.6 && !game.host.seats[who].away,
        "it rolled {went} m"
    );
    game.run(HZ * 4, |_, _| still());
    assert!(game.host.seats[who].away);
    // It wakes, and plays on.
    game.friends[0].asleep = false;
    game.run(HZ * 4, |_, _| still());
    assert!(!game.host.seats[who].away && game.all_along());
}

#[test]
fn a_race_is_not_held_up_by_whoever_stands_still() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::default());
    game.run(250, |_, _| still());
    let ring = Mode::default().course().unwrap().ring;
    let (host, me) = (&mut game.host, 0);
    // Nobody's hands do this, so it is asked of the host alone.
    host.place(
        me,
        ring + glam::Vec3::new(0.0, 1.0, 0.0),
        glam::Vec3::new(0.0, -3.0, 0.0),
    );
    for _ in 0..HZ * 40 {
        host.step();
    }
    assert!(host.seats[me].place.is_some() && host.stage == Stage::Play);
    for _ in 0..HZ * 25 {
        host.step();
    }
    assert_eq!(host.stage, Stage::Done);
}

#[test]
fn a_device_that_makes_something_else_of_it_says_so_and_plays_the_next() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::Knockout);
    game.run(200, wild);
    let d = &mut game.friends[0];
    // Until one falls where this device has a sum of its own to set against it.
    for at in 0..400 {
        d.friend.told(&mut d.shown, ToFriend::Check(at, 1));
    }
    assert_eq!(d.friend.standing, Standing::Waiting);
    game.run(HZ * 2, wild);
    let who = seat(&game.host, 1);
    assert!(game.host.seats[who].away);
    assert_eq!(game.friends[0].friend.standing, Standing::Waiting);
    game.play(Mode::Fuse);
    game.run(200, wild);
    assert!(game.all_along() && !game.host.seats[who].away);
}

#[test]
fn a_sum_of_a_game_whose_start_was_lost_is_not_held_against_the_one_before() {
    let mut game = Game::new(&[1]);
    game.play(Mode::Knockout);
    game.run(200, wild);
    let d = &mut game.friends[0];
    let run = game.host.run.wrapping_add(1);
    let ticks = ToFriend::Ticks {
        run,
        from: 0,
        used: 0,
        turns: Vec::new(),
    };
    d.friend.told(&mut d.shown, ticks);
    for at in 0..400 {
        d.friend.told(&mut d.shown, ToFriend::Check(at, 1));
    }
    assert_eq!(d.friend.standing, Standing::Playing);
    assert!(matches!(d.friend.wants(), Some(Has::Ticks { .. })));
}

/// The relay lets 300 messages a second by from the host, and 100 at once.
#[test]
fn eight_players_stay_well_under_what_the_relay_lets_by() {
    let mut game = Game::new(&[1, 2, 3, 4, 5, 6, 7]);
    game.play(Mode::Knockout);
    game.run(HZ, wild);
    let before = game.told;
    game.run(HZ * 10, wild);
    let each = (game.told - before) / 10;
    println!("{each} messages a second");
    assert!(each < 170, "{each} a second");
    // Everyone catching up at once is still no flood.
    for d in &mut game.friends {
        d.down.dead = true;
    }
    game.run(HZ * 5, wild);
    for d in &mut game.friends {
        d.down.dead = false;
    }
    for _ in 0..10 {
        let before = game.told;
        game.run(HZ, wild);
        assert!(
            game.told - before < 290,
            "{} in a second",
            game.told - before
        );
    }
    assert!(game.all_along());
    assert!(game.friends.iter().all(|d| !d.friend.is_stuck()));
}

#[test]
fn a_connection_that_blinks_between_games_costs_nobody_the_next() {
    let mut game = Game::new(&[1, 2]);
    game.play(Mode::Paint);
    game.join(5);
    while game.host.stage != Stage::Done {
        game.run(10, wild);
    }
    game.run(HZ, |_, _| still());
    assert_eq!(game.friends[2].friend.standing, Standing::Waiting);
    // The host's connection goes and comes; nobody is told.
    for c in [1, 2, 5] {
        game.hosting.went(c);
    }
    game.run(HZ * 4, |_, _| still());
    assert_eq!(game.hosting.colors(), [0, 1, 2, 5]);
    for d in &game.friends[..2] {
        assert_eq!(d.shown.stage, Stage::Done, "the result went");
    }
    // In a lobby it does not begin again and again for them.
    game.host.act(Action::Mode(Mode::Knockout));
    game.run(HZ, |_, _| still());
    let run = game.host.run;
    game.run(HZ * 8, |_, _| still());
    assert_eq!(game.host.run, run);
    assert!(game.all_along());
}

#[test]
fn whoever_catches_up_holds_up_nobody() {
    let mut game = Game::new(&[1, 2, 3, 4, 5, 6, 7]);
    game.play(Mode::Knockout);
    game.run(HZ * 2, wild);
    let dead = |game: &mut Game, n: usize, dead: bool| {
        for d in &mut game.friends[..n] {
            d.down.dead = dead;
        }
    };
    dead(&mut game, 3, true);
    game.run(HZ * 10, wild);
    dead(&mut game, 3, false);
    for _ in 0..HZ * 8 {
        game.run(1, wild);
        for d in &game.friends[3..] {
            assert!(!d.friend.is_stuck(), "{} was held up", d.color);
        }
    }
    let behind = |g: &Game| {
        let all = g
            .friends
            .iter()
            .map(|d| tick(&d.shown).abs_diff(tick(&g.host)));
        all.max().unwrap()
    };
    assert!(behind(&game) < 60, "{} ticks", behind(&game));
    // All of them at once, as when it is the host's connection.
    dead(&mut game, 7, true);
    game.run(HZ * 10, wild);
    dead(&mut game, 7, false);
    game.run(HZ * 14, wild);
    assert!(behind(&game) < 60, "{} ticks", behind(&game));
}
