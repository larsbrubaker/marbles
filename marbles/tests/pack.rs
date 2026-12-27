//! Races of five or more on one picture: nobody is left out of it, and a bubble brings them back
//! behind the rest, on the road, the same every time.

mod bot;

use bot::Bot;
use glam::Vec3;
use marbles::course::Map;
use marbles::mode::Mode;
use marbles::pack::{FLOAT, LEFT, PACK};
use marbles::run::{Action, Hurry, Session, Stage};
use marbles::sim::{Command, Event, Sim, HZ};

/// One rolls the course and the rest stand still. How many bubbles there were.
fn led(map: Map) -> usize {
    let course = map.course();
    let mut sim = Sim::along(course, PACK);
    sim.keep_together();
    sim.go();
    let mut bot = Bot::new(course, course.lines[0]);
    let mut lifted = 0;
    let mut since = [0u32; PACK];
    let mut fell = [0u32; PACK];
    for tick in 0..HZ * 150 {
        let lead = bot.command(&sim, 0);
        sim.step(&[lead]);
        for (who, event) in sim.take_events() {
            match event {
                Event::Lifted => {
                    lifted += 1;
                    since[who] = tick;
                }
                Event::Back if who == 0 => bot.again(sim.state(0).checkpoint),
                Event::Back if fell[who] == 0 => {
                    let took = tick - since[who];
                    assert!(took >= FLOAT, "{} let one go after {took}", map.name());
                    let ahead = sim.standings();
                    let at = |i| ahead.iter().position(|w| *w == i);
                    assert!(at(0) < at(who), "{} put one ahead", map.name());
                    let far = sim.marble(who).at.distance(sim.marble(0).at);
                    assert!(far < LEFT, "{} put one down {far} m off", map.name());
                }
                Event::Back => fell[who] = 0,
                Event::Fell => fell[who] = 1,
                _ => {}
            }
        }
        if sim.state(0).finished.is_some() {
            return lifted;
        }
        for who in 1..PACK {
            let far = sim.marble(who).at.distance(sim.marble(0).at);
            let off = sim.state(who).falling() || sim.state(0).falling();
            assert!(off || sim.afloat(who).is_some() || far <= LEFT + 0.5);
        }
    }
    panic!("{} was never finished", map.name());
}

#[test]
fn nobody_is_left_behind_on_any_course() {
    for map in Map::ALL {
        let lifted = led(map);
        println!("{}: {lifted}", map.name());
        assert!(lifted >= PACK - 1, "{}", map.name());
    }
}

#[test]
fn a_bubble_can_be_wound_back() {
    let course = Map::Timber.course();
    let mut sim = Sim::along(course, PACK);
    sim.keep_together();
    sim.go();
    let mut bot = Bot::new(course, course.lines[0]);
    while sim.afloat(1).is_none_or(|age| age < 40) {
        let lead = bot.command(&sim, 0);
        sim.step(&[lead]);
    }
    let saved = sim.save();
    let run = |sim: &mut Sim| {
        for _ in 0..HZ * 3 {
            sim.step(&[Command::default(), Command::new(glam::Vec2::X, false)]);
        }
        sim.hash()
    };
    let first = run(&mut sim);
    assert!(sim.afloat(1).is_none());
    assert!(sim.restore(&saved));
    assert_eq!(run(&mut sim), first);
}

#[test]
fn a_race_is_one_picture_from_five_on() {
    for players in 1..=8 {
        let mut s = Session::with(players);
        s.act(Action::Mode(Mode::Race(Map::Timber)));
        s.act(Action::Restart);
        assert_eq!(s.is_pack(), players >= PACK);
        assert_eq!(s.stage, Stage::Play);
        // Fewer each have a picture of their own, and are left alone.
        for _ in 0..HZ * 3 {
            s.step();
        }
        // By way of each checkpoint, as whoever leads would come.
        for c in &Map::Timber.course().checkpoints[1..=2] {
            s.place(0, c.at + Vec3::Z * 0.4, Vec3::ZERO);
            for _ in 0..HZ / 2 {
                s.step();
            }
        }
        assert!(s.sim.afloat(0).is_none(), "{players}");
        assert_eq!(
            players > 1 && s.sim.afloat(1).is_some(),
            players >= PACK,
            "{players}"
        );
    }
}

#[test]
fn a_bubble_waits_for_a_leader_who_falls() {
    let course = Map::Timber.course();
    let mut sim = Sim::along(course, PACK);
    sim.keep_together();
    sim.go();
    let mut bot = Bot::new(course, course.lines[0]);
    while sim.afloat(1).is_none_or(|age| age < 40) {
        let lead = bot.command(&sim, 0);
        sim.step(&[lead]);
    }
    sim.place(0, Vec3::new(30.0, 30.0, 2.0), Vec3::ZERO);
    let mut fell = false;
    for _ in 0..HZ * 14 {
        sim.step(&[]);
        fell |= sim.state(0).falling();
        for (who, event) in sim.take_events() {
            if who > 0 && event == Event::Back {
                assert!(!sim.state(0).falling(), "{who} was put down meanwhile");
                let far = sim.marble(who).at.distance(sim.marble(0).at);
                assert!(far < LEFT, "{who} is {far} m off");
            }
        }
    }
    assert!(fell);
    assert!((1..PACK).all(|i| sim.afloat(i).is_none()));
}

/// They are told on the one picture everybody looks at, and on their phones.
#[test]
fn a_race_that_ends_soon_says_so_on_the_shared_picture() {
    let mut s = Session::with(PACK);
    s.act(Action::Mode(Mode::Race(Map::Timber)));
    s.act(Action::Restart);
    let course = Map::Timber.course();
    s.net.told = true;
    s.hurry = Hurry::Night;
    for _ in 0..HZ * 4 {
        s.step();
    }
    for c in course.checkpoints[1..]
        .iter()
        .map(|c| c.at)
        .chain([course.ring])
    {
        s.place(0, c + Vec3::Z * 0.4, -Vec3::Y);
        for _ in 0..40 {
            s.step();
        }
    }
    assert_eq!(s.seats[0].place, Some(0));
    let mut heard = Vec::new();
    while s.stage == Stage::Play {
        s.step();
        if let Some(word) = &s.bout.shout {
            if heard.last() != Some(&word.text) {
                heard.push(word.text.clone());
            }
        }
    }
    let end = &heard[heard.len().saturating_sub(4)..];
    assert_eq!(end, ["10 SECONDS", "3", "2", "1"]);
}
