//! The Big One: the ball rolls back and is held, bridges come down for whoever runs ahead, and one
//! hand or eight get it home on every hill.

use glam::{Vec2, Vec3};
use marbles::course::MARBLE_R;
use marbles::hill::{self, near, Hill, BIG_R, GAP};
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Command, Sim, HZ};

const BESIDE: f32 = 2.15;

/// Pushes toward `way` in the world, as a hand would.
fn to(way: Vec2) -> Command {
    Command::new(way.clamp_length_max(1.0), false)
}

/// Goes to a spot and stops there.
fn go(sim: &Sim, who: usize, spot: Vec2) -> Command {
    let off = spot - sim.marble(who).at.truncate();
    to(off * 1.2 - sim.velocity(who).truncate() * 0.35)
}

/// The shut gate at this rest's way out.
fn shut(sim: &Sim, hill: &Hill, rest: usize) -> Option<usize> {
    hill.ways_out[rest].filter(|i| !sim.is_open(*i))
}

/// One of the first `many` pushing, the rest being idle: one of them runs ahead when a bridge is shut.
fn hand(sim: &Sim, who: usize, many: usize) -> Command {
    let hill = sim.hill().unwrap();
    let (reached, _) = sim.climbed();
    let ball = sim.things()[0].at.truncate();
    let own = sim.marble(who).at.truncate();
    // Up onto a deck past its posts, not into them.
    let rest = hill.rests[reached];
    let past = own - rest.middle.truncate();
    let on = past.dot(rest.way);
    if reached > 0 && (-6.0..-2.2).contains(&on) && past.perp_dot(rest.way).abs() < 2.2 {
        let side = rest.way.perp() * past.dot(rest.way.perp()).signum();
        let lane = rest.middle.truncate() + side * 1.6 + rest.way * (on + 1.5);
        return go(sim, who, lane);
    }
    if let Some(gate) = shut(sim, hill, reached) {
        let g = hill.gates[gate];
        let hinge = g.hinge.truncate();
        let on = (own - hinge).dot(g.way);
        let plank = hinge + near(g.way) * BESIDE;
        // Whoever is nearest the button goes for it.
        let far = |i: &usize| sim.marble(*i).at.distance(g.button);
        let runner = (0..many).min_by(|a, b| far(a).total_cmp(&far(b)));
        if Some(who) == runner {
            // Along the deck's near side, clear of the ball, and only then ahead.
            let aside = (own - plank).dot(near(g.way)).abs();
            let spot = if on < -0.3 && aside > 0.25 {
                plank + g.way * on.min(-0.8)
            } else if on < GAP + 0.2 {
                plank + g.way * (GAP + 0.6)
            } else {
                g.button.truncate()
            };
            return go(sim, who, spot);
        }
        // The rest wait behind the ball.
        let slot = (who as f32 % 4.0 - 1.0) * 0.9;
        return go(sim, who, ball - g.way * 2.2 + g.way.perp() * slot);
    }
    let next = hill.rests[(reached + 1).min(hill.top())];
    let line = next.middle.truncate();
    let off = ball - line;
    let along = off.dot(next.way);
    // Onto the middle of the climb, and up it.
    let aim = line + next.way * (along + 2.5).min(0.0);
    let way = (aim - ball).normalize_or(next.way);
    let back = own - ball;
    if who > 3 {
        // Four is as many as fit behind it: the rest keep out of their way.
        let slot = way.perp() * (who as f32 - 5.5) * 0.9;
        return go(sim, who, ball - way * 3.4 + slot);
    }
    let behind = -back.dot(way);
    if behind < 0.6 {
        // Round the ball: past its side, then behind it.
        let side = way.perp()
            * if back.dot(way.perp()) > 0.0 {
                1.0
            } else {
                -1.0
            };
        let clear = BIG_R + MARBLE_R + 0.12;
        let spot = match back.dot(side) > clear - 0.3 {
            true => ball + side * clear - way * 1.4,
            false => ball + side * (clear + 0.1) + way * back.dot(way),
        };
        return go(sim, who, spot);
    }
    let slot = way.perp() * ((who % 3) as f32 - 1.0).min(sim.players() as f32 - 1.0) * 0.45;
    let slot = if sim.players() == 1 { Vec2::ZERO } else { slot };
    to((ball - way * 0.6 + slot - own).normalize() * 1.0)
}

/// Ticks to get the ball home, or None if it is not there in four minutes.
fn run(hill: usize, players: usize, idle: usize) -> Option<u32> {
    let mut sim = Sim::climb(hill::get(hill), players + idle);
    sim.go();
    let mut last = 0;
    for tick in 0..HZ * 240 {
        let commands: Vec<Command> = (0..players).map(|i| hand(&sim, i, players)).collect();
        sim.step(&commands);
        let (reached, home) = sim.climbed();
        if reached != last {
            last = reached;
            println!(
                "  {hill} with {players}: rest {reached} at {:.1}",
                tick as f32 / 60.0
            );
        }
        if home {
            let falls: u32 = (0..players).map(|i| sim.state(i).falls).sum();
            println!(
                "{hill} with {players}: {:.1} s, {falls} falls",
                tick as f32 / 60.0
            );
            return Some(tick);
        }
    }
    let at = sim.things()[0].at;
    println!(
        "{hill} with {players}: stuck at {at}, marble {}",
        sim.marble(0).at
    );
    None
}

#[test]
fn one_hand_or_eight_get_it_home_on_every_hill() {
    let mut stuck = Vec::new();
    for n in 0..hill::many() {
        for players in [1, 2, 4, 8] {
            if run(n, players, 0).is_none() {
                stuck.push((n, players));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:?}");
}

#[test]
fn whoever_is_left_pushing_can_still_do_it() {
    let mut stuck = Vec::new();
    for n in 0..hill::many() {
        for (players, idle) in [(1, 2), (1, 7), (2, 6)] {
            if run(n, players, idle).is_none() {
                stuck.push((n, players, idle));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:?}");
}

#[test]
fn whoever_hung_back_is_with_the_rest_once_they_steer() {
    let mut sim = Sim::climb(hill::get(0), 3);
    sim.go();
    let rest = sim.hill().unwrap().rests[2];
    // The ball has got on without the last of them.
    for r in 1..3 {
        let at = sim.hill().unwrap().rests[r].middle;
        sim.place_big(at + Vec3::Z * BIG_R);
        sim.step(&[]);
    }
    for i in 0..2 {
        sim.place(
            i,
            rest.middle - (rest.way * 2.0).extend(-MARBLE_R),
            Vec3::ZERO,
        );
    }
    let was = sim.marble(2).at;
    sim.step(&[]);
    assert!(sim.marble(2).at.distance(was) < 0.1);
    sim.step(&[to(Vec2::X); 3]);
    assert!(sim.marble(2).at.distance(rest.middle) < 5.0);
}

#[test]
fn whoever_runs_ahead_is_left_there() {
    let hill = hill::get(0);
    let mut sim = Sim::climb(hill, 2);
    sim.go();
    let ahead = hill.gates[0].button + Vec3::Z * MARBLE_R;
    sim.place(1, ahead, Vec3::ZERO);
    assert!(ahead.distance(sim.things()[0].at) > 14.0);
    for _ in 0..HZ {
        sim.step(&[to(Vec2::X * 0.02); 2]);
    }
    assert!(sim.marble(1).at.distance(ahead) < 2.0);
    assert!(sim.is_open(0));
}

/// A ball on the first climb, with nobody near.
fn on_the_slope() -> Sim {
    let hill = hill::get(0);
    let mut sim = Sim::climb(hill, 2);
    sim.go();
    let up = hill.course.roads[1];
    sim.place_big((up.a + up.b) / 2.0 + Vec3::Z * (BIG_R + 0.05));
    sim
}

#[test]
fn it_rolls_back_until_it_has_come_to_a_rest() {
    let mut sim = on_the_slope();
    let from = sim.things()[0].at;
    for _ in 0..HZ * 3 {
        sim.step(&[]);
    }
    assert!(sim.things()[0].at.z < from.z - 0.3, "it stayed on a slope");
    assert_eq!(sim.climbed(), (0, false));
    // On a rest, pushed back down, it stays.
    let rest = sim.hill().unwrap().rests[1];
    sim.place_big(rest.middle + Vec3::Z * BIG_R);
    for _ in 0..HZ {
        sim.step(&[]);
    }
    assert_eq!(sim.climbed().0, 1);
    let above = rest.middle + (rest.way * 2.0).extend(MARBLE_R);
    for i in 0..2 {
        let side = (near(rest.way) * (i as f32 - 0.5) * 0.8).extend(0.0);
        sim.place(i, above + side, Vec3::ZERO);
    }
    for _ in 0..HZ * 4 {
        sim.step(&[to(-rest.way); 2]);
    }
    let off = sim.things()[0].at - rest.middle;
    assert!(
        off.length() < 3.0 && off.z > BIG_R - 0.1,
        "it got past: {off}"
    );
}

#[test]
fn a_shut_bridge_stops_the_ball_and_not_a_marble() {
    let hill = hill::get(0);
    let mut sim = Sim::climb(hill, 1);
    sim.go();
    let (rest, gate) = (hill.rests[1], hill.gates[0]);
    sim.place_big(rest.middle + Vec3::Z * BIG_R);
    let behind = rest.middle - (rest.way * 1.6).extend(-MARBLE_R);
    sim.place(0, behind, Vec3::ZERO);
    for _ in 0..HZ * 4 {
        sim.step(&[to(rest.way)]);
    }
    let on = (sim.things()[0].at - gate.hinge).truncate().dot(gate.way);
    assert!(on < -BIG_R + 0.1 && !sim.is_open(0), "{on}");
    sim.place(0, gate.button + Vec3::Z * MARBLE_R, Vec3::ZERO);
    for _ in 0..HZ {
        sim.step(&[]);
    }
    assert!(sim.is_open(0));
    // And now it goes over.
    sim.place(0, behind, Vec3::ZERO);
    sim.place_big(rest.middle + Vec3::Z * BIG_R);
    for _ in 0..HZ * 4 {
        sim.step(&[hand(&sim, 0, 1)]);
    }
    let on = (sim.things()[0].at - gate.hinge).truncate().dot(gate.way);
    assert!(on > GAP, "{on}");
}

#[test]
fn a_climb_winds_back_to_the_bit() {
    let mut sim = Sim::climb(hill::get(2), 3);
    sim.go();
    let play = |sim: &mut Sim, ticks: u32| {
        for _ in 0..ticks {
            let commands: Vec<Command> = (0..3).map(|i| hand(sim, i, 3)).collect();
            sim.step(&commands);
        }
        sim.hash()
    };
    play(&mut sim, HZ * 9);
    let saved = sim.save();
    let there = play(&mut sim, HZ * 12);
    assert!(sim.restore(&saved));
    assert_eq!(play(&mut sim, HZ * 12), there);
}

#[test]
fn it_is_over_for_everyone_when_the_ball_is_home() {
    let mut s = Session::with(3);
    s.mode = Mode::Big(0);
    s.act(Action::Restart);
    for _ in 0..HZ * 5 {
        s.step();
    }
    assert_eq!(s.stage, Stage::Play);
    let hill = hill::get(0);
    // From rest to rest: it cannot be home before it has been held at each.
    for rest in &hill.rests[1..] {
        s.sim.place_big(rest.middle + Vec3::Z * (BIG_R + 0.02));
        for _ in 0..30 {
            s.step();
        }
    }
    assert_eq!(s.stage, Stage::Done);
    let time = s.team_time();
    assert!(time > HZ * 2 && s.seats.iter().all(|x| x.place.is_none()));
    s.step();
    assert_eq!(s.team_time(), time);
    assert_eq!(s.mode.next_level(), Some(Mode::Big(1)));
}
