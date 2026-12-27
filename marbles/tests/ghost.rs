//! The ghost of the best run: it goes where that run went, a slower run leaves it be, it can be
//! kept as text, and there is none where others play.

mod bot;

use glam::Vec2;
use marbles::ghost::Trail;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage, HZ};

/// Rolls a level to its finish, waiting `late` ticks at a checkpoint; where it was at each tick.
fn play(s: &mut Session, late: u32) -> Vec<glam::Vec3> {
    let course = s.mode.course().unwrap();
    let mut bot = bot::Bot::new(course, course.lines[0]);
    let (mut out, mut waited) = (Vec::new(), 0);
    while s.stage == Stage::Play {
        // Its push is in the world, and a hand's is on the screen.
        let push = bot.command(&s.sim, 0).push.map(|p| f32::from(p) / 127.0);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let hand = (
            Vec2::new(push[0] - push[1], push[0] + push[1]) * half,
            false,
        );
        let wait = s.sim.state(0).checkpoint > 1 && waited < late;
        waited += u32::from(wait);
        s.seats[0].hand = if wait { (Vec2::ZERO, true) } else { hand };
        s.step();
        if s.sim.state(0).started.is_some() {
            out.push(s.sim.marble(0).at);
        }
        assert!(out.len() < (HZ * 600) as usize, "it never got there");
    }
    out
}

fn begin(mode: Mode) -> Session {
    let mut s = Session::new();
    s.act(Action::Mode(mode));
    s.act(Action::Pick(Steer::Stick));
    s
}

#[test]
fn it_goes_where_the_best_run_went() {
    let mut s = begin(Mode::Level(0));
    let went = play(&mut s, 0);
    let (of, trail) = s.new_ghost().expect("a first run is the best one");
    assert_eq!(of, Mode::Level(0));
    let trail = trail.clone();
    assert_eq!(trail.took, s.sim.state(0).clock());
    for (tick, at) in went.iter().enumerate() {
        let there = trail.at(tick as f32).unwrap_or(*at);
        assert!(there.distance(*at) < 0.12, "tick {tick}: {there} for {at}");
    }
    assert!(s.new_ghost().is_none(), "it is told of once");
    // It is a few kilobytes, and reads back.
    let text = trail.text();
    println!("{} s: {} bytes", trail.took / HZ, text.len());
    assert!(text.len() < 100 * went.len() / HZ as usize + 100);
    let back = Trail::read(&text).unwrap();
    for tick in 0..trail.took {
        let (a, b) = (
            trail.at(tick as f32).unwrap(),
            back.at(tick as f32).unwrap(),
        );
        assert!(a.distance(b) < 0.02);
    }
    for bad in [
        "",
        "12",
        "12 ",
        "x !!!!!!!!!",
        "12 !!!!",
        "12 \u{1}!!!!!!!!",
        "12 ééééé",
    ] {
        assert!(Trail::read(bad).is_none(), "{bad:?}");
    }
    // A slower run leaves it be; one as quick beats a slow one that was kept.
    s.act(Action::Restart);
    play(&mut s, HZ * 3);
    assert!(s.new_ghost().is_none());
    let mut slow = begin(Mode::Level(0));
    play(&mut slow, HZ * 3);
    let kept = slow.new_ghost().unwrap().1.clone();
    let mut s = begin(Mode::Level(0));
    assert_eq!(s.wants_ghost(), Some(Mode::Level(0)));
    s.give_ghost(Some(kept));
    assert_eq!(s.wants_ghost(), None);
    play(&mut s, 0);
    assert!(s.new_ghost().is_some());
}

#[test]
fn a_kept_one_is_asked_for_whenever_its_course_comes_up() {
    let mut s = begin(Mode::Level(0));
    play(&mut s, 0);
    let best = s.new_ghost().unwrap().1.clone();
    // The game may have run on a while before whoever keeps them is asked.
    let mut s = begin(Mode::Level(2));
    s.step();
    assert_eq!(s.wants_ghost(), Some(Mode::Level(2)));
    s.give_ghost(None);
    s.act(Action::Mode(Mode::Level(0)));
    s.act(Action::Pick(Steer::Stick));
    s.step();
    assert_eq!(s.wants_ghost(), Some(Mode::Level(0)));
    s.give_ghost(Some(best));
    assert_eq!(s.wants_ghost(), None);
    play(&mut s, HZ);
    assert!(s.new_ghost().is_none(), "a slower run took its place");
}

#[test]
fn a_run_given_up_is_no_part_of_the_next() {
    let mut s = begin(Mode::Level(0));
    s.seats[0].hand = (Vec2::Y, false);
    for _ in 0..240 {
        s.step();
    }
    // The key is still down as the next begins.
    s.act(Action::Restart);
    s.seats[0].hand = (Vec2::Y, false);
    s.step();
    let start = s.sim.marble(0).at;
    play(&mut s, 0);
    let trail = s.new_ghost().unwrap().1.clone();
    assert!(trail.at(0.0).unwrap().distance(start) < 0.1);
    let end = trail.at(trail.took as f32 - 30.0).unwrap();
    assert!(end.distance(s.sim.marble(0).at) < 8.0, "{end}");
}

#[test]
fn there_is_none_with_others_or_off_the_courses() {
    assert_eq!(begin(Mode::Knockout).wants_ghost(), None);
    let mut s = begin(Mode::Level(1));
    s.net.online = Some(0);
    assert_eq!(s.wants_ghost(), None);
}
