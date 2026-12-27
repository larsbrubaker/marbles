//! What steel, rubber, ghost and magnet do, where they come from, and that they wind back.

use glam::{Vec2, Vec3};
use marbles::arena::TOP;
use marbles::bot;
use marbles::course::MARBLE_R;
use marbles::power::{Power, LASTS};
use marbles::sim::{Command, Event, Sim, HZ};

fn at(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, TOP + MARBLE_R)
}

/// How fast the second marble goes after the first rolls into it, and the first.
fn meet(powers: [Option<Power>; 2]) -> [f32; 2] {
    let mut sim = Sim::arena(2, Some(1));
    for (who, power) in powers.into_iter().enumerate() {
        if let Some(p) = power {
            sim.become_power(who, p);
        }
    }
    sim.place(0, at(-0.9, 0.0), Vec3::X * 4.0);
    sim.place(1, at(0.3, 0.0), Vec3::ZERO);
    (0..14).for_each(|_| sim.step(&[]));
    [0, 1].map(|i| sim.velocity(i).x)
}

#[test]
fn steel_shoves_more_and_is_shoved_less() {
    let glass = meet([None, None])[1];
    assert!(meet([Some(Power::Steel), None])[1] > glass * 1.25);
    assert!(meet([None, Some(Power::Steel)])[1] < glass * 0.75);
}

#[test]
fn marbles_pass_through_a_ghost_and_it_ends_clear_of_them() {
    let [first, second] = meet([None, Some(Power::Ghost)]);
    assert!(first > 2.5 && second.abs() < 0.01, "{first} {second}");
    // One that sits in another when its time is up stays a ghost until they part.
    let mut sim = Sim::arena(2, Some(1));
    sim.become_power(1, Power::Ghost);
    for _ in 0..LASTS + 30 {
        sim.place(0, at(0.0, 0.0), Vec3::ZERO);
        sim.place(1, at(0.2, 0.0), Vec3::ZERO);
        sim.step(&[]);
    }
    assert_eq!(sim.power(1), Some(Power::Ghost));
    sim.place(1, at(2.0, 0.0), Vec3::ZERO);
    sim.step(&[]);
    assert_eq!(sim.power(1), None);
    sim.place(0, at(0.9, 0.0), Vec3::X * 4.0);
    (0..14).for_each(|_| sim.step(&[]));
    assert!(sim.velocity(1).x > 1.0, "solid again");
}

#[test]
fn rubber_hops_and_glass_does_not() {
    let hop = |power: Option<Power>| {
        let mut sim = Sim::arena(1, Some(1));
        if let Some(p) = power {
            sim.become_power(0, p);
        }
        sim.place(0, at(-2.0, 0.6), Vec3::ZERO);
        let mut high = 0.0f32;
        for tick in 0..90 {
            sim.step(&[Command::new(Vec2::X, tick < 40)]);
            high = high.max(sim.marble(0).at.z - TOP - MARBLE_R);
        }
        assert!(!sim.state(0).falling());
        high
    };
    assert!(hop(None) < 0.05);
    assert!(hop(Some(Power::Rubber)) > 0.45);
}

#[test]
fn a_magnet_drags_the_near_and_leaves_the_far() {
    let mut sim = Sim::arena(3, Some(1));
    sim.become_power(0, Power::Magnet);
    sim.place(0, at(0.0, 0.4), Vec3::ZERO);
    sim.place(1, at(1.9, 0.4), Vec3::ZERO);
    sim.place(2, at(-4.2, 0.4), Vec3::ZERO);
    (0..30).for_each(|_| sim.step(&[]));
    assert!(sim.velocity(1).x < -0.5, "{}", sim.velocity(1));
    assert!(sim.velocity(2).length() < 0.05);
}

#[test]
fn tokens_come_up_are_taken_and_wind_back() {
    let (mut taken, mut kinds) = (0, [0; 4]);
    for round in 0..8 {
        let mut sim = Sim::arena(4, Some(round));
        sim.go();
        let mut kept = None;
        let mut after = Vec::new();
        for tick in 0..HZ * 30 {
            if kept.is_none() && (0..4).any(|i| sim.power(i).is_some()) {
                kept = Some((tick, sim.save()));
            }
            let c: Vec<Command> = (0..4).map(|i| bot::command(&sim, i)).collect();
            sim.step(&c);
            if kept.is_some() {
                after.push((c, sim.hash()));
            }
            for (_, e) in sim.take_events() {
                if let Event::Took(p) = e {
                    taken += 1;
                    kinds[p as usize] += 1;
                }
            }
        }
        if let Some((_, saved)) = kept {
            assert!(sim.restore(&saved));
            for (c, hash) in after {
                sim.step(&c);
                assert_eq!(sim.hash(), hash, "round {round}");
            }
        }
    }
    println!("{taken} taken: {kinds:?}");
    assert!(taken >= 16 && kinds.iter().all(|k| *k > 0), "{kinds:?}");
}

#[test]
fn no_token_comes_up_once_the_round_is_won() {
    let mut sim = Sim::arena(3, Some(1));
    sim.go();
    while sim.token().is_none() {
        sim.step(&[]);
    }
    sim.settle();
    for _ in 0..HZ * 5 {
        sim.step(&[]);
        assert!(sim.token().is_none());
    }
}
