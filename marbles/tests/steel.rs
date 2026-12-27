//! Steel holds a marble whichever way it faces: round a loop, along a wall and down one, with
//! nothing asked of the player but to keep going.

use glam::Vec2;
use marbles::course::{Course, Map};
use marbles::level::Level;
use marbles::levels;
use marbles::sim::{Command, Sim, HZ};

fn course(pieces: &str) -> &'static Course {
    let text = format!("name Test\nworld magnet\nroad 4 0.2\n{pieces}\n");
    let level = Level::read(&text).expect("a level");
    &Box::leak(Box::new(level)).course
}

/// A number from the last: the tests' own chance.
fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed >> 8
}

#[test]
fn holding_one_way_goes_round_and_up_and_down() {
    for pieces in ["loop", "wall 5", "drop 5", "loop\nwall 3\nloop\ndrop 4"] {
        for push in [0.45, 0.7, 1.0] {
            let mut sim = Sim::along(course(pieces), 1);
            let mut steepest = 1.0f32;
            for _ in 0..HZ * 40 {
                sim.step(&[Command::new(Vec2::NEG_Y * push, false)]);
                steepest = steepest.min(sim.held(0).map_or(1.0, |h| h.up.z));
                if sim.state(0).finished.is_some() {
                    break;
                }
            }
            let s = sim.state(0);
            let at = sim.marble(0).at;
            assert!(s.finished.is_some(), "{pieces:?} at {push}: stuck at {at}");
            assert_eq!(s.falls, 0, "{pieces:?} at {push}");
            assert!(steepest < 0.1, "it never left the level: {steepest}");
        }
    }
}

#[test]
fn a_marble_may_stop_on_the_ceiling_and_go_on() {
    let mut sim = Sim::along(course("loop"), 1);
    let go = Command::new(Vec2::NEG_Y * 0.7, false);
    while sim.held(0).is_none_or(|h| h.up.z > -0.8) {
        sim.step(&[go]);
        assert!(sim.state(0).tick < HZ * 20);
    }
    for _ in 0..HZ {
        sim.step(&[Command::new(Vec2::ZERO, true)]);
    }
    let there = sim.marble(0).at;
    for _ in 0..HZ * 5 {
        sim.step(&[Command::new(Vec2::ZERO, true)]);
    }
    assert!(
        sim.marble(0).at.distance(there) < 0.05,
        "it slid {}",
        sim.marble(0).at.distance(there)
    );
    // Let go, wound up as far as it goes: it bursts on round and is not thrown off.
    for _ in 0..HZ * 15 {
        sim.step(&[go]);
        assert_eq!(sim.state(0).falls, 0);
    }
    assert!(sim.state(0).finished.is_some());
}

#[test]
fn nobody_is_thrown_off_whatever_they_do() {
    let magnet = (0..levels::many()).filter(|n| levels::get(*n).course.map == Map::Magnet);
    for n in magnet.step_by(2) {
        let course = &levels::get(n).course;
        let mut sim = Sim::along(course, 8);
        let mut seed = n as u32;
        let mut hands = [Command::default(); 8];
        let mut thrown = Vec::new();
        for tick in 0..HZ * 60 {
            for hand in &mut hands {
                if next(&mut seed).is_multiple_of(20) {
                    let part = |s: &mut u32| (next(s) % 201) as f32 / 100.0 - 1.0;
                    // Mostly on down the way, or they would never leave the start.
                    let push = Vec2::new(part(&mut seed), part(&mut seed) - 0.7);
                    *hand = Command::new(push, next(&mut seed).is_multiple_of(4));
                }
            }
            let on: Vec<bool> = (0..8).map(|i| sim.held(i).is_some()).collect();
            sim.step(&hands);
            for (who, was_on) in on.iter().enumerate() {
                let at = sim.marble(who).at;
                assert!(at.is_finite());
                let falls = sim.state(who).falling() && *was_on;
                if falls {
                    thrown.push((tick, who, at));
                }
            }
        }
        assert!(thrown.is_empty(), "level {n}: {thrown:?}");
    }
}

#[test]
fn a_run_on_steel_winds_back_to_the_bit() {
    let mut sim = Sim::on(Map::Magnet, 2);
    let hand = |t: u32| {
        [
            Command::new(Vec2::X, t % 90 > 70),
            Command::new(Vec2::new(0.8, 0.1), false),
        ]
    };
    (0..150).for_each(|t| sim.step(&hand(t)));
    assert!(sim.held(1).is_some(), "at {}", sim.marble(1).at);
    let saved = sim.save();
    (150..400).for_each(|t| sim.step(&hand(t)));
    let end = sim.hash();
    assert!(sim.restore(&saved));
    (150..400).for_each(|t| sim.step(&hand(t)));
    assert_eq!(sim.hash(), end);
}
