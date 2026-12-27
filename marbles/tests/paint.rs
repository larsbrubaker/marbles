//! Wet Paint: what is painted and by whom, that paint speeds and slows, and that whole matches
//! end with the most floor winning. They run the real simulation and session.

use glam::{Vec2, Vec3};
use marbles::course::MARBLE_R;
use marbles::mode::Mode;
use marbles::pitch::{local, on, world, Contest, HALF};
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Command, Sim, HZ};

fn at(x: f32, y: f32) -> Vec3 {
    on(Vec2::new(x, y)) + Vec3::Z * MARBLE_R
}

fn push(x: f32, y: f32, button: bool) -> Command {
    Command::new(world(Vec2::new(x, y)), button)
}

/// Two marbles, the second out of the way in a corner.
fn two() -> Sim {
    let mut sim = Sim::painting(2);
    sim.place(0, at(-5.0, 0.9), Vec3::ZERO);
    sim.place(1, at(5.0, -2.2), Vec3::ZERO);
    sim
}

#[test]
fn a_marble_paints_where_it_rolls_once_it_counts() {
    let mut sim = two();
    for _ in 0..30 {
        sim.step(&[push(1.0, 0.0, false)]);
    }
    assert_eq!(sim.covered().0, [0, 0], "before GO");
    sim.go();
    for _ in 0..50 {
        sim.step(&[push(1.0, 0.0, false)]);
    }
    let here = local(sim.marble(0).at.truncate());
    assert_eq!(sim.paint_at(here), Some(0));
    assert_eq!(sim.paint_at(here + Vec2::Y * 0.8), None);
    let (each, all) = sim.covered();
    assert!(
        each[0] > 30 && each[1] > 0 && all > 1000,
        "{each:?} of {all}"
    );
    // The other takes it by rolling over it.
    sim.place(0, at(-5.0, -2.2), Vec3::ZERO);
    sim.place(1, at(here.x, here.y), Vec3::ZERO);
    sim.step(&[]);
    assert_eq!(sim.paint_at(here), Some(1));
}

#[test]
fn a_burst_splashes_wide() {
    let mut sim = two();
    sim.go();
    let mut wide = [0; 2];
    for (i, burst) in [false, true].into_iter().enumerate() {
        sim.place(0, at(-5.0, 2.0 - 2.5 * i as f32), Vec3::ZERO);
        for t in 0..50 {
            sim.step(&[push(1.0, 0.0, burst && t < 30)]);
        }
        let y = 2.0 - 2.5 * i as f32;
        let there = |k: i32| sim.paint_at(Vec2::new(-4.2 + k as f32 * 0.2, y + 0.75)) == Some(0);
        wide[i] = (0..12).filter(|k| there(*k)).count();
    }
    assert!(wide[0] == 0 && wide[1] >= 4, "{wide:?}");
}

#[test]
fn own_paint_is_fast_and_anothers_sticky() {
    // How far a marble rolls along a strip that `by` has painted first.
    let far = |by: Option<usize>| {
        let mut sim = two();
        sim.go();
        if let Some(by) = by {
            for x in 0..40 {
                sim.place(by, at(-5.6 + x as f32 * 0.28, 2.9), Vec3::ZERO);
                sim.step(&[]);
            }
        }
        sim.place(1, at(5.0, -2.2), Vec3::ZERO);
        sim.place(0, at(-5.0, 2.9), Vec3::ZERO);
        for _ in 0..70 {
            sim.step(&[push(1.0, 0.0, false)]);
        }
        local(sim.marble(0).at.truncate()).x
    };
    let (own, bare, theirs) = (far(Some(0)), far(None), far(Some(1)));
    assert!(
        own > bare + 0.3 && bare > theirs + 0.5,
        "{own} {bare} {theirs}"
    );
}

#[test]
fn going_back_a_while_comes_out_the_same() {
    let mut sim = Sim::painting(5);
    sim.go();
    let run = |sim: &mut Sim| {
        for t in 0..400u32 {
            let c = |i: u32| {
                let k = (t / 25 + i) % 4;
                push(
                    [1.0, 0.0, -1.0, 0.3][k as usize],
                    [0.2, 1.0, 0.0, -1.0][k as usize],
                    t % 90 < 25,
                )
            };
            sim.step(&[c(0), c(1), c(2), c(3), c(4)]);
        }
    };
    run(&mut sim);
    let saved = sim.save();
    run(&mut sim);
    let hash = sim.hash();
    assert!(sim.restore(&saved));
    assert_ne!(sim.hash(), hash);
    run(&mut sim);
    assert_eq!(sim.hash(), hash);
}

#[test]
fn matches_with_bots_end_at_the_bell_and_the_most_floor_wins() {
    for people in [1, 2, 5, 8] {
        let mut s = Session::with(people);
        s.mode = Mode::Paint;
        s.act(Action::Restart);
        assert_eq!(s.seats.len(), if people == 1 { 4 } else { people });
        for seat in &mut s.seats {
            seat.bot = true;
        }
        let mut ticks = 0;
        while s.stage == Stage::Play {
            s.step();
            ticks += 1;
            assert!(ticks < HZ * 100, "{people}");
            for i in 0..s.seats.len() {
                let p = local(s.sim.marble(i).at.truncate()).abs();
                assert!(p.cmplt(HALF).all(), "{i} got out: {p}");
            }
        }
        let (each, all) = s.sim.covered();
        println!("{people}: {:?} {each:?} of {all}", s.bout.scores);
        assert!(
            each.iter().sum::<u32>() * 100 > all * 70,
            "{each:?} of {all}"
        );
        assert!(each.iter().min().unwrap() * 4 > *each.iter().max().unwrap());
        let first = s.seats.iter().position(|x| x.place == Some(0)).unwrap();
        assert_eq!(each[first], *each.iter().max().unwrap());
        assert_eq!(s.bout.clock.winner, Some(first));
    }
    assert!(Contest::Paint.walls().len() == 10);
}

#[test]
fn level_at_the_bell_is_a_draw() {
    let mut s = Session::with(2);
    s.mode = Mode::Paint;
    s.act(Action::Restart);
    while s.stage == Stage::Play {
        s.step();
    }
    let (each, _) = s.sim.covered();
    assert_eq!(each[0], each[1]);
    assert_eq!(s.bout.clock.winner, None);
    assert!(s.seats.iter().all(|x| x.place == Some(0)));
}
