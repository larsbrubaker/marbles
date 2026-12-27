//! Tethered: the cord holds one who is over the edge, all go back together, and its courses can
//! be crossed by one hand and by several.

mod bot;

use glam::Vec3;
use marbles::course::{Kind, MARBLE_R};
use marbles::levels;
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Command, Event, Sim, HZ};

const BRAKE: Command = Command {
    push: [0, 0],
    button: true,
};

/// Two on the first course, side by side in the middle of its first planks.
fn on_planks() -> (Sim, Vec3) {
    let course = &levels::tied(0).course;
    let mut sim = Sim::tied(course, 2);
    let planks: Vec<_> = (course.roads.iter())
        .filter(|r| r.kind == Kind::Plank)
        .take(2)
        .map(|r| (r.a + r.b) / 2.0 + Vec3::Z * MARBLE_R)
        .collect();
    sim.place(0, planks[0], Vec3::ZERO);
    sim.place(1, planks[1], Vec3::ZERO);
    let out = (planks[0] - planks[1]).normalize();
    (sim, out)
}

#[test]
fn a_marble_over_the_edge_hangs_while_the_other_holds() {
    let (mut sim, out) = on_planks();
    let from = sim.marble(0).at;
    sim.place(0, from + out * 1.1, Vec3::ZERO);
    for _ in 0..HZ {
        sim.step(&[Command::default(), BRAKE]);
    }
    let hung = sim.marble(0).at;
    assert!(hung.z < from.z - 0.4, "it is over the edge: {hung}");
    assert_eq!(sim.state(0).falls + sim.state(1).falls, 0);
    // Without the cord it would long have gone.
    sim.step(&[]);
    let mut alone = Sim::along(&levels::tied(0).course, 2);
    alone.place(0, from + out * 1.1, Vec3::ZERO);
    for _ in 0..HZ * 2 {
        alone.step(&[]);
    }
    assert!(alone.state(0).falls > 0);
}

#[test]
fn one_lost_sends_all_back_to_the_furthest_any_reached() {
    let course = &levels::tied(0).course;
    let mut sim = Sim::tied(course, 3);
    let there = course.checkpoints[2].at + Vec3::Z * MARBLE_R;
    for i in 0..3 {
        sim.place(i, there + Vec3::X * (i as f32 - 1.0), Vec3::ZERO);
    }
    for _ in 0..20 {
        sim.step(&[BRAKE; 3]);
    }
    assert!((0..3).all(|i| sim.state(i).checkpoint == 2));
    sim.take_events();
    sim.place(1, there + Vec3::new(30.0, 0.0, -20.0), Vec3::ZERO);
    for _ in 0..HZ {
        sim.step(&[]);
    }
    let falls: Vec<u32> = (0..3).map(|i| sim.state(i).falls).collect();
    assert_eq!(falls, [0, 1, 0]);
    let back = sim.take_events();
    for i in 0..3 {
        assert!(back.contains(&(i, Event::Back)), "{i}: {back:?}");
        assert!(sim.marble(i).at.distance(there) < 2.5);
    }
}

#[test]
fn a_run_winds_back_to_the_bit() {
    let (mut sim, _) = on_planks();
    let run = |sim: &mut Sim| {
        for t in 0..300u32 {
            let push = |i: u32| Command {
                push: [((t / 30 + i) % 3) as i8 * 40 - 40, -70],
                button: t % 80 < 20,
            };
            sim.step(&[push(0), push(1)]);
        }
    };
    let saved = sim.save();
    run(&mut sim);
    let hash = sim.hash();
    assert!(sim.restore(&saved));
    run(&mut sim);
    assert_eq!(sim.hash(), hash);
}

#[test]
fn nobody_starts_on_a_tight_cord() {
    for players in 2..=8 {
        let sim = Sim::tied(&levels::tied(0).course, players);
        let cords = sim.cords();
        assert_eq!(cords.len(), players - if players > 4 { 2 } else { 1 });
        for [a, b] in cords {
            let far = sim.marble(a).at.distance(sim.marble(b).at);
            assert!(far <= marbles::tether::SLACK, "{players}: {a}-{b} {far}");
        }
    }
}

#[test]
fn a_phone_that_goes_leaves_no_dead_weight() {
    let mut s = Session::with(2);
    s.mode = Mode::Tether(0);
    s.act(Action::Restart);
    let from = [s.sim.marble(0).at.y, s.sim.marble(1).at.y];
    s.seats[0].away = true;
    s.seats[1].hand = (glam::Vec2::new(0.35, -0.35), false);
    for _ in 0..HZ * 4 {
        s.step();
    }
    let went = |i: usize| from[i] - s.sim.marble(i).at.y;
    assert!(
        went(0) > 1.0 && (went(0) - went(1)).abs() < 0.5,
        "{} {}",
        went(0),
        went(1)
    );
}

#[test]
fn a_run_that_is_over_keeps_its_time_whoever_goes() {
    let mut s = Session::with(2);
    s.mode = Mode::Tether(0);
    s.act(Action::Restart);
    let ring = levels::tied(0).course.ring;
    let v = Vec3::Y * -3.0;
    for _ in 0..HZ * 8 {
        s.step();
    }
    // One behind the other, so the cord is slack.
    for i in 0..2 {
        s.place(i, ring - v * (0.3 + 0.3 * i as f32), v);
    }
    for _ in 0..HZ * 5 {
        s.step();
    }
    assert_eq!(s.stage, Stage::Done);
    let time = s.team_time();
    assert!(time > HZ * 5);
    // They made it together: nobody came first.
    assert!(s.seats.iter().all(|x| x.place.is_none()));
    for seat in &mut s.seats {
        seat.away = true;
    }
    assert_eq!(s.team_time(), time);
}

#[test]
fn one_who_has_gone_follows_somebody_still_on_the_way() {
    let mut s = Session::with(3);
    s.mode = Mode::Tether(0);
    s.act(Action::Restart);
    for _ in 0..HZ * 3 {
        s.step();
    }
    let ring = levels::tied(0).course.ring;
    let v = Vec3::Y * -3.0;
    s.place(0, ring - v * 0.3, v);
    // The rest just behind.
    let behind = Vec3::new(-0.6, 1.4, 0.0);
    let on =
        |s: &Session, at: Vec3| s.sim.below(at + Vec3::Z * 3.0).unwrap().0 + Vec3::Z * MARBLE_R;
    for i in 1..3 {
        let at = on(&s, ring + behind + Vec3::X * 1.2 * (i as f32 - 1.0));
        s.place(i, at, Vec3::ZERO);
    }
    s.seats[1].away = true;
    for _ in 0..HZ / 2 {
        s.step();
    }
    assert!(s.sim.state(0).finished.is_some());
    let from = s.sim.marble(1).at.y;
    s.seats[2].hand = (glam::Vec2::new(-0.35, 0.35), false);
    for _ in 0..HZ {
        s.step();
    }
    // Side by side with the one it follows, not hauled along after it.
    let apart = s.sim.marble(2).at.y - s.sim.marble(1).at.y;
    assert!(s.sim.marble(1).at.y > from + 0.5 && apart < 0.4, "{apart}");
}

#[test]
fn one_hand_or_several_get_across_every_course() {
    for n in 0..levels::many_tied() {
        for players in [1, 2, 4, 8] {
            let mut s = Session::with(players);
            s.mode = Mode::Tether(n as u16);
            s.act(Action::Restart);
            assert_eq!(s.seats.len(), players.max(2));
            let course = &levels::tied(n).course;
            let mut bots: Vec<_> = (0..players)
                .map(|_| bot::Bot::new(course, course.lines[0]))
                .collect();
            // A cord snags on a corner now and then: whoever gets nowhere backs off, further each
            // time, as a player would.
            let mut was = vec![(s.sim.marble(0).at, 0); players];
            let mut ticks = 0;
            while s.stage == Stage::Play && ticks < HZ * 400 {
                for (i, b) in bots.iter_mut().enumerate() {
                    let at = s.sim.marble(i).at;
                    if ticks % (HZ * 3) == HZ * 3 - 1 {
                        let stuck = at.distance(was[i].0) < 0.4;
                        was[i] = (at, if stuck { was[i].1 + 1 } else { 0 });
                        if stuck {
                            let far = |p: &(f32, f32, f32)| (p.0 - at.x).hypot(p.1 - at.y);
                            let line = course.lines[0];
                            let near = (0..line.len())
                                .min_by(|a, b| far(&line[*a]).total_cmp(&far(&line[*b])));
                            b.next = near.unwrap_or(0).saturating_sub(was[i].1 % 3);
                        }
                    }
                    if s.sim.state(i).falling() {
                        b.again(s.sim.state(i).checkpoint);
                    }
                    let c = b.command(&s.sim, i);
                    let push = glam::Vec2::new(c.push[0].into(), c.push[1].into()) / 127.0;
                    let right = marbles::look::to_world(glam::Vec2::X);
                    let up = marbles::look::to_world(glam::Vec2::Y);
                    s.seats[i].hand = (glam::Vec2::new(push.dot(right), push.dot(up)), false);
                }
                s.step();
                ticks += 1;
            }
            println!(
                "{n} with {players}: {} s, {} falls, checkpoint {} of {}, at {:?}",
                ticks / HZ,
                s.team_falls(),
                s.sim.state(0).checkpoint,
                course.checkpoints.len() - 1,
                (0..s.seats.len())
                    .map(|i| (s.sim.marble(i).at.truncate(), bots[i.min(players - 1)].next))
                    .collect::<Vec<_>>()
            );
            assert_eq!(s.stage, Stage::Done, "course {n} with {players}");
            assert!(s.team_falls() < 12, "{} falls", s.team_falls());
        }
    }
}
