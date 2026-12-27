//! Friends on their own screens, through a relay: the real `State` at every end and gfg-pad's real
//! sockets. What a slow connection does to the game itself is `friends.rs`.

mod relay;

use std::thread;
use std::time::{Duration, Instant};

use agg_gui::event::Key;
use marbles::controller::Controller;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::online;
use marbles::run::{Action, Stage};
use marbles::view::{Shared, Site, State};
use relay::relay;

fn screen(site: &str) -> Shared {
    let s = State::share();
    s.borrow_mut().meet(Site {
        origin: site.to_string(),
        path: "/play/marbles/".into(),
    });
    s
}

/// Frames for everyone until `done`, at this machine's own pace.
fn until(all: &[&Shared], what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed().as_secs() < 20, "never happened: {what}");
        for s in all {
            s.borrow_mut().advance(1.0 / 60.0);
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn colors(s: &Shared) -> Vec<usize> {
    s.borrow().session.seats.iter().map(|s| s.color).collect()
}

#[test]
fn a_friend_with_the_link_plays_on_their_own_screen() {
    let site = relay();
    let host = screen(&site);
    // Everyone is asked how they steer before anything else.
    host.borrow_mut().act(Action::Friends);
    assert!(host.borrow().online().is_none());
    host.borrow_mut().act(Action::Pick(Steer::Stick));
    until(&[&host], "the room", || {
        host.borrow().online().unwrap().is_open()
    });
    host.borrow_mut().act(Action::Invite);
    let page = host.borrow_mut().to_send.take().unwrap();
    let room = online::invited(page.split_once('?').unwrap().1).unwrap();

    let friend = screen(&site);
    friend.borrow_mut().join(&room);
    friend.borrow_mut().act(Action::Pick(Steer::Swipe));
    assert!(friend.borrow().session.notice.is_some());
    let both = [&host, &friend];
    until(&both, "the friend in the lobby", || {
        colors(&friend) == [0, 1]
    });
    assert_eq!(colors(&host), [0, 1]);
    assert!(friend.borrow().session.notice.is_none());
    assert_eq!(friend.borrow().session.stage, Stage::Lobby);
    // Being host is not being first in the picture: each has their own marble.
    assert_eq!(
        (host.borrow().session.me, friend.borrow().session.me),
        (0, 1)
    );

    // Either may choose and start.
    friend.borrow_mut().act(Action::Mode(Mode::Fuse));
    until(&both, "the friend's choice", || {
        friend.borrow().session.mode == Mode::Fuse
    });
    friend.borrow_mut().act(Action::Go);
    until(&both, "the game", || {
        friend.borrow().session.stage == Stage::Play
    });
    assert_eq!(host.borrow().session.stage, Stage::Play);
    // A bot makes up the numbers, the same on both.
    assert_eq!(colors(&host), colors(&friend));
    assert_eq!(colors(&host).len(), 4);
    friend.borrow_mut().hands().key(&Key::ArrowUp, true);
    until(&both, "their push at the host's", || {
        host.borrow().session.sim.velocity(1).length() > 1.0
    });

    // The friend's page is closed: the host plays on, and the next game is without them.
    drop(friend);
    until(&[&host], "the friend gone", || {
        host.borrow().session.seats[1].away
    });
    host.borrow_mut().act(Action::Mode(Mode::Paint));
    until(&[&host], "a lobby of one", || colors(&host) == [0]);
}

#[test]
fn when_the_host_goes_the_friend_is_told_and_can_leave() {
    let site = relay();
    let host = screen(&site);
    host.borrow_mut().act(Action::Friends);
    host.borrow_mut().act(Action::Pick(Steer::Stick));
    until(&[&host], "the room", || {
        host.borrow().online().unwrap().is_open()
    });
    let page = host.borrow().online().unwrap().invitation.page.clone();
    let room = online::invited(page.split_once('?').unwrap().1).unwrap();
    let friend = screen(&site);
    friend.borrow_mut().join(&room);
    friend.borrow_mut().act(Action::Pick(Steer::Stick));
    until(&[&host, &friend], "the friend in the lobby", || {
        colors(&friend) == [0, 1]
    });
    host.borrow_mut().act(Action::Menu);
    until(&[&host, &friend], "the friend told", || {
        friend.borrow().session.notice.is_some()
    });
    friend.borrow_mut().act(Action::Menu);
    assert!(friend.borrow().online().is_none() && friend.borrow().session.notice.is_none());
    assert_eq!(friend.borrow().session.stage, Stage::Choose);
    friend.borrow_mut().act(Action::Pick(Steer::Stick));
    assert_eq!(friend.borrow().session.stage, Stage::Play);
}

/// A friend's page that is still in the room is not a phone, whatever this screen does next.
#[test]
fn a_friend_left_behind_is_not_a_controller() {
    let site = relay();
    let host = screen(&site);
    host.borrow_mut().act(Action::Together);
    let phone = State::share();
    phone.borrow_mut().controller = Controller::join(&site, "ABC234");
    let friend = screen(&site);
    friend.borrow_mut().join("ABC234");
    friend.borrow_mut().act(Action::Pick(Steer::Stick));
    // The relay here has one room, so both of them are in the party's.
    until(&[&host, &phone, &friend], "the phone alone", || {
        colors(&host).len() == 1
    });
    for _ in 0..200 {
        for s in [&host, &phone, &friend] {
            s.borrow_mut().advance(1.0 / 60.0);
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(colors(&host), [0]);
}
