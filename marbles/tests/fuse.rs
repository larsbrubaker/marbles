//! Short Fuse: who is lit, how it is handed on, what the boom does, and that whole matches with
//! bots end. They run the real simulation and session.

use glam::Vec3;
use marbles::arena::TOP;
use marbles::course::MARBLE_R;
use marbles::fuse::beats;
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Command, Event, Sim, HZ};

const STILL: Command = Command {
    push: [0, 0],
    button: false,
};

fn at(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, TOP + MARBLE_R)
}

/// A round of `players`, apart and still, run to where one is lit.
fn lit(players: usize, round: u32) -> Sim {
    let mut sim = Sim::fused(players, round);
    sim.go();
    while sim.lit().is_none() {
        sim.step(&vec![STILL; players]);
        assert!(sim.state(0).tick < 3 * HZ, "nobody was lit");
    }
    sim.take_events();
    sim
}

#[test]
fn a_touch_hands_it_on_and_not_straight_back() {
    let mut sim = lit(3, 1);
    let who = sim.lit().unwrap().who;
    let other = (who + 1) % 3;
    let third = (who + 2) % 3;
    for (i, x) in [(who, 0.0), (other, 2.0), (third, -4.0)] {
        sim.place(i, at(x, 0.0), Vec3::ZERO);
    }
    let run = |sim: &mut Sim, ticks: u32| (0..ticks).for_each(|_| sim.step(&[STILL; 3]));
    run(&mut sim, 15);
    assert!(sim.is_lit(who), "nobody is near");
    sim.place(other, at(2.0 * MARBLE_R + 0.01, 0.0), Vec3::ZERO);
    run(&mut sim, 1);
    assert!(sim.is_lit(other));
    assert!(sim.take_events().contains(&(other, Event::Lit)));
    // Still together, it stays for a while, and then goes back.
    for tick in 0..40 {
        sim.place(who, at(0.0, 0.0), Vec3::ZERO);
        sim.place(other, at(2.0 * MARBLE_R + 0.01, 0.0), Vec3::ZERO);
        run(&mut sim, 1);
        assert!(sim.is_lit(other), "back after {tick}");
    }
    for _ in 0..20 {
        sim.place(who, at(0.0, 0.0), Vec3::ZERO);
        sim.place(other, at(2.0 * MARBLE_R + 0.01, 0.0), Vec3::ZERO);
        run(&mut sim, 1);
    }
    assert!(sim.is_lit(who));
}

#[test]
fn the_boom_puts_out_only_who_holds_it_and_another_is_lit() {
    for round in 1..12 {
        let mut sim = lit(4, round);
        let first = sim.lit().unwrap();
        let burns = first.boom - first.since;
        assert!((15 * HZ..=20 * HZ).contains(&burns), "{burns}");
        for i in 0..4 {
            sim.place(i, at(i as f32 * 1.9 - 2.8, 0.0), Vec3::ZERO);
        }
        while sim.lit().is_some() {
            sim.step(&[STILL; 4]);
        }
        let out: Vec<usize> = (0..4).filter(|i| sim.state(*i).out).collect();
        assert_eq!(out, [first.who]);
        let booms = |e: &(usize, Event)| matches!(e.1, Event::Boom(_)) && e.0 == first.who;
        assert_eq!(sim.take_events().iter().filter(|e| booms(e)).count(), 1);
        while sim.lit().is_none() {
            sim.step(&[STILL; 4]);
        }
        assert_ne!(sim.lit().unwrap().who, first.who);
    }
}

#[test]
fn falling_off_is_no_way_out() {
    let mut sim = lit(3, 2);
    let who = sim.lit().unwrap().who;
    sim.place(who, at(20.0, 0.0), Vec3::ZERO);
    for _ in 0..2 * HZ {
        sim.step(&[STILL; 3]);
    }
    let state = sim.state(who);
    assert!(state.falls == 1 && !state.falling() && !state.out);
    assert!(sim.is_lit(who));
}

#[test]
fn the_beat_quickens_to_the_end() {
    let gaps: Vec<u32> = {
        let at: Vec<u32> = (0..20 * HZ).rev().filter(|t| beats(*t)).collect();
        at.windows(2).map(|w| w[0] - w[1]).collect()
    };
    assert!(gaps.windows(2).all(|w| w[1] <= w[0]), "{gaps:?}");
    assert!(gaps[0] >= 36 && *gaps.last().unwrap() <= 8, "{gaps:?}");
}

#[test]
fn going_back_a_while_comes_out_the_same() {
    let mut sim = lit(4, 3);
    let ways = |t: u32| -> Vec<Command> {
        let push = |i: u32| Command {
            push: [
                ((t / 20 + i) % 3) as i8 * 60 - 60,
                40 - ((i + t / 31) % 3) as i8 * 40,
            ],
            button: (t / 40 + i).is_multiple_of(5),
        };
        (0..4).map(push).collect()
    };
    let run = |sim: &mut Sim| (0..25 * HZ).for_each(|t| sim.step(&ways(t)));
    let saved = sim.save();
    run(&mut sim);
    let hash = sim.hash();
    assert!((0..4).any(|i| sim.state(i).out));
    assert!(sim.restore(&saved));
    run(&mut sim);
    assert_eq!(sim.hash(), hash);
}

#[test]
fn matches_with_bots_end_with_a_winner() {
    for people in [1, 2, 5, 8] {
        let mut s = Session::with(people);
        s.mode = Mode::Fuse;
        s.act(Action::Restart);
        assert_eq!(s.seats.len(), people.max(4));
        for seat in &mut s.seats {
            seat.bot = true;
        }
        let (mut ticks, mut handed) = (0, 0);
        let mut last = None;
        while s.stage == Stage::Play {
            s.step();
            ticks += 1;
            let now = s.sim.lit().map(|l| l.who);
            handed += u32::from(now != last && now.is_some() && last.is_some());
            last = now;
            assert!(ticks < HZ * 60 * 8, "{people}: {:?}", s.bout.scores);
        }
        println!(
            "{people}: {:?} in {} s, handed on {handed}",
            s.bout.scores,
            ticks / HZ
        );
        assert!(handed > 8, "it is hardly passed: {handed}");
        assert_eq!(s.seats.iter().filter(|x| x.place == Some(0)).count(), 1);
    }
}
