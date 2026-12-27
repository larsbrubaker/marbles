//! Friends on their own screens, through a relay: the real `State` at every end and gfg-pad's real
//! sockets. What a slow connection does to the game itself is `friends.rs`.

use std::thread;
use std::time::{Duration, Instant};

use agg_gui::event::Key;
use gfg_net::kit::{relay, slow_relay};
use marbles::controller::Controller;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::night::Part;
use marbles::online;
use marbles::run::{Action, Stage};
use marbles::view::{Shared, Site, State};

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

/// A host in its lobby, and what a friend opens to join it.
fn hosted(site: &str) -> (Shared, String) {
    let host = screen(site);
    host.borrow_mut().act(Action::Friends);
    host.borrow_mut().act(Action::Pick(Steer::Stick));
    until(&[&host], "the room", || {
        host.borrow().online().unwrap().is_open()
    });
    let page = host.borrow().online().unwrap().invitation.page.clone();
    let room = online::invited(page.split_once('?').unwrap().1).unwrap();
    (host, room)
}

fn joined(site: &str, room: &str) -> Shared {
    let friend = screen(site);
    friend.borrow_mut().join(room);
    friend.borrow_mut().act(Action::Pick(Steer::Stick));
    friend
}

fn hosts(s: &Shared) -> bool {
    s.borrow().online().is_some_and(|o| o.is_host())
}

fn tick(s: &Shared) -> u32 {
    s.borrow().session.sim.state(0).tick
}

/// A race with a host and two friends, a second in.
fn race(site: &str) -> (Shared, [Shared; 2], String) {
    let (host, room) = hosted(site);
    let one = joined(site, &room);
    until(&[&host, &one], "the first friend", || {
        colors(&one) == [0, 1]
    });
    let two = joined(site, &room);
    until(&[&host, &one, &two], "the second friend", || {
        colors(&one) == [0, 1, 2] && colors(&two) == [0, 1, 2]
    });
    host.borrow_mut().act(Action::Go);
    until(&[&host, &one, &two], "the race", || {
        tick(&one) > 60 && tick(&two) > 60
    });
    (host, [one, two], room)
}

#[test]
fn a_host_who_leaves_hands_the_race_on_and_may_come_back() {
    let site = relay();
    let (host, [one, two], room) = race(&site);
    for s in [&one, &two] {
        s.borrow_mut().hands().key(&Key::ArrowUp, true);
    }
    until(&[&host, &one, &two], "both well on their way", || {
        let s = host.borrow();
        (1..3).all(|i| {
            s.session
                .sim
                .marble(i)
                .at
                .distance(s.session.sim.marble(0).at)
                > 4.0
        })
    });
    // The page is hidden: it says so on its way out, and sleeps.
    host.borrow_mut().leave();
    let before = tick(&one);
    until(&[&one, &two], "a new host", || hosts(&one) || hosts(&two));
    {
        // Its picture stays where it was: on its own player.
        let new = if hosts(&one) { &one } else { &two };
        let s = &new.borrow().session;
        let far = s.seats[s.me].focus.distance(s.sim.marble(s.me).at);
        assert!(far < 3.0, "it looks {far} away");
        let views: Vec<usize> = new.borrow().places().iter().map(|p| p.0).collect();
        assert_eq!(views, [s.me]);
    }
    until(&[&one, &two], "the race going on", || {
        tick(&one) > before + 90 && tick(&two) > before + 90
    });
    assert!(hosts(&one) != hosts(&two), "two hosts");
    for s in [&one, &two] {
        let s = s.borrow();
        assert_eq!(s.session.stage, Stage::Play);
        assert!(s.session.notice.is_none() && s.session.seats[0].away);
    }
    // It wakes, and is a friend with its own marble in the same race.
    let all = [&host, &one, &two];
    until(&all, "the first host back", || {
        let one = one.borrow();
        !one.session.seats[0].away && tick(&host) + 60 > one.session.sim.state(0).tick
    });
    assert!(!hosts(&host));
    assert_eq!(host.borrow().session.me, 0);
    // Whoever has the link still finds them.
    let late = joined(&site, &room);
    let all = [&host, &one, &two, &late];
    until(&all, "someone late looking on", || {
        let late = late.borrow();
        late.session.net.watching && late.session.sim.state(0).tick > 60
    });
    assert_eq!(colors(&late), [0, 1, 2]);
}

#[test]
fn a_host_that_only_falls_silent_loses_the_room() {
    let site = relay();
    let (host, [one, two], _) = race(&site);
    // Its phone is locked: the socket is open and nothing comes.
    let before = tick(&one);
    until(&[&one, &two], "the race going on", || {
        hosts(&one) != hosts(&two) && tick(&one) > before + 120 && tick(&two) > before + 120
    });
    let new = if hosts(&one) { &one } else { &two };
    let all = [&host, &one, &two];
    until(&all, "the first host a friend", || {
        !hosts(&host) && !new.borrow().session.seats[0].away
    });
    assert!(hosts(new));
    // And from the new host too it goes on.
    new.borrow_mut().act(Action::Menu);
    let left: Vec<&Shared> = all
        .into_iter()
        .filter(|s| !std::rc::Rc::ptr_eq(s, new))
        .collect();
    let before = tick(left[0]);
    until(&left, "a third host", || {
        left.iter().any(|s| hosts(s)) && left.iter().all(|s| tick(s) > before + 60)
    });
}

/// The relay gives the room to somebody whose connection is so poor that they give up on it first.
#[test]
fn a_room_given_too_late_strands_nobody() {
    let site = slow_relay(1, Duration::from_millis(4600));
    let (host, [one, two], _) = race(&site);
    let before = tick(&one);
    drop(host);
    let on = |s: &Shared| tick(s) > before + 120 && s.borrow().session.notice.is_none();
    until(&[&one, &two], "both in the race going on", || {
        hosts(&one) != hosts(&two) && on(&one) && on(&two)
    });
}

#[test]
fn a_link_opened_with_nobody_there_opens_the_room() {
    let site = relay();
    let (host, room) = hosted(&site);
    // The host went off to send the link, and has not come back.
    let friend = joined(&site, &room);
    until(&[&friend], "a room of their own", || hosts(&friend));
    until(&[&friend], "its lobby", || {
        let f = friend.borrow();
        f.session.stage == Stage::Lobby && f.session.notice.is_none()
    });
    until(&[&host, &friend], "both in it", || {
        colors(&host).len() == 2 && colors(&friend) == colors(&host)
    });
    assert!(!hosts(&host));
    assert_ne!(host.borrow().session.me, friend.borrow().session.me);
}

#[test]
fn friends_have_a_party_night() {
    let site = relay();
    let (host, room) = hosted(&site);
    let friend = joined(&site, &room);
    let both = [&host, &friend];
    until(&both, "the friend in the lobby", || {
        colors(&friend) == [0, 1]
    });
    friend.borrow_mut().act(Action::Night);
    until(&both, "the card on both", || {
        both.iter().all(|s| {
            let s = s.borrow();
            s.session
                .night
                .as_ref()
                .is_some_and(|n| n.part == Part::Card)
        })
    });
    until(&both, "the first round", || {
        friend.borrow().session.stage == Stage::Play && tick(&friend) > 30
    });
    // Nobody stops it.
    friend.borrow_mut().act(Action::Mode(Mode::Level(0)));
    host.borrow_mut().act(Action::Go);
    let first = host.borrow().session.mode;
    {
        // The friend comes last.
        let mut h = host.borrow_mut();
        for (i, seat) in h.session.seats.iter_mut().enumerate() {
            seat.place = Some(i);
        }
        h.session.stage = Stage::Done;
        h.session.stage_age = 60.0;
    }
    let pick = |s: &Shared| match s.borrow().session.night.as_ref().map(|n| n.part) {
        Some(Part::Pick(who, offer)) => Some((who, offer)),
        _ => None,
    };
    until(&both, "the pick on both", || {
        pick(&host).is_some() && pick(&friend) == pick(&host)
    });
    assert_eq!(host.borrow().session.mode, first);
    let (who, offer) = pick(&friend).unwrap();
    assert_eq!(who, 1);
    host.borrow_mut().act(Action::Mode(offer[0]));
    friend.borrow_mut().act(Action::Mode(offer[1]));
    until(&both, "the second round", || {
        let f = friend.borrow();
        f.session.mode == offer[1] && f.session.stage == Stage::Play
    });
}

/// A big screen, a phone in front of it, and a friend somewhere else.
#[test]
fn a_friend_far_away_plays_with_a_big_screen() {
    let site = relay();
    let tv = screen(&site);
    tv.borrow_mut().act(Action::Together);
    let room = tv.borrow().room().unwrap().to_string();
    let phone = State::share();
    let mut c = Controller::join(&site, &room).unwrap();
    c.act(Action::Pick(Steer::Swipe));
    phone.borrow_mut().controller = Some(c);
    until(&[&tv, &phone], "the phone", || colors(&tv) == [0]);
    tv.borrow_mut().act(Action::Invite);
    let page = tv.borrow_mut().to_send.take().unwrap();
    assert_eq!(
        online::invited(page.split_once('?').unwrap().1).unwrap(),
        room
    );
    let friend = joined(&site, &room);
    let all = [&tv, &phone, &friend];
    until(&all, "the friend in the lobby", || {
        colors(&tv) == [0, 1] && colors(&friend) == [0, 1]
    });
    friend.borrow_mut().act(Action::Go);
    until(&all, "the race on both", || {
        tick(&tv) > 60 && tick(&friend) > 60
    });
    // Each push is seen on the other screen, and the big one shows only who is in front of it.
    friend.borrow_mut().hands().key(&Key::ArrowUp, true);
    until(&all, "the friend's push", || {
        tv.borrow().session.sim.velocity(1).length() > 1.0
    });
    friend.borrow_mut().hands().key(&Key::ArrowUp, false);
    phone.borrow_mut().hands().key(&Key::ArrowUp, true);
    until(&all, "the phone's push", || {
        friend.borrow().session.sim.velocity(0).length() > 1.0
    });
    assert_eq!(tv.borrow().places().len(), 1);
    assert_eq!(tv.borrow().places()[0].0, 0);

    // A big screen that is gone is waited for: its players are there, and the room is not the
    // friend's to take.
    drop(tv);
    until(&[&phone, &friend], "the friend waiting", || {
        friend.borrow().session.notice.is_some()
    });
    for _ in 0..600 {
        phone.borrow_mut().advance(1.0 / 60.0);
        friend.borrow_mut().advance(1.0 / 60.0);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(!hosts(&friend));
    friend.borrow_mut().act(Action::Menu);
    assert!(friend.borrow().online().is_none() && friend.borrow().session.notice.is_none());
    assert_eq!(friend.borrow().session.stage, Stage::Choose);
    friend.borrow_mut().act(Action::Pick(Steer::Stick));
    assert_eq!(friend.borrow().session.stage, Stage::Play);
}
