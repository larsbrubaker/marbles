//! Core Heist and Marble Football: the rules one by one, and whole matches played by bots.

use glam::{Vec2, Vec3};
use marbles::course::MARBLE_R;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::pitch::{base, local, on, team, world, Contest, Hold, HALF};
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Command, Event, Sim, HZ};

fn spot(x: f32, y: f32) -> Vec3 {
    on(Vec2::new(x, y)) + Vec3::Z * MARBLE_R
}

fn along(x: f32, y: f32) -> Vec3 {
    world(Vec2::new(x, y)).extend(0.0)
}

fn live(contest: Contest, players: usize) -> Sim {
    let mut sim = Sim::pitch(contest, players);
    sim.go();
    sim
}

fn run(sim: &mut Sim, ticks: u32, commands: &[Command]) -> Vec<(usize, Event)> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        sim.step(commands);
        out.extend(sim.take_events());
    }
    out
}

#[test]
fn a_shot_into_the_net_is_a_goal_and_a_burst_goes_further() {
    let mut sim = live(Contest::Football, 4);
    sim.place_thing(0, on(Vec2::new(5.4, 0.0)) + Vec3::Z * 0.62, Vec3::ZERO);
    sim.place(0, spot(4.0, 0.0), along(5.0, 0.0));
    let events = run(&mut sim, 60, &[]);
    assert!(events.contains(&(0, Event::Goal(true))), "{events:?}");
    assert_eq!(sim.goals(), [1, 0]);
    // One goal is one goal, however long the ball lies there; then everyone is back.
    run(&mut sim, HZ * 3, &[]);
    assert_eq!(sim.goals(), [1, 0]);
    assert!(local(sim.things()[0].at.truncate()).length() < 0.1);

    let far = |hold: u32| {
        let mut sim = live(Contest::Football, 2);
        sim.place(0, spot(-1.6, 0.0), Vec3::ZERO);
        let push = Vec2::X;
        run(&mut sim, hold, &[Command::new(world(push), true)]);
        let mut fast = 0.0f32;
        for _ in 0..40 {
            run(&mut sim, 1, &[Command::new(world(push), false)]);
            fast = fast.max(local(sim.thing_velocity(0).truncate()).x);
        }
        fast
    };
    assert!(far(40) > far(0) * 1.3, "{} {}", far(40), far(0));
}

#[test]
fn a_core_is_taken_dragged_home_and_scored() {
    let mut sim = live(Contest::Heist, 4);
    // Out of the way of what is looked at.
    sim.place(1, spot(5.9, 3.0), Vec3::ZERO);
    sim.place(3, spot(5.9, -3.0), Vec3::ZERO);
    sim.place(0, spot(4.3, 0.6), Vec3::ZERO);
    let toward = |sim: &Sim, to: Vec2| {
        let at = local(sim.marble(0).at.truncate());
        Command::new(world((to - at).clamp_length_max(1.0)), false)
    };
    let mut events = Vec::new();
    for _ in 0..HZ * 2 {
        let c = toward(&sim, base(1));
        sim.step(&[c]);
        events.extend(sim.take_events());
        if sim.carries(0) {
            break;
        }
    }
    assert!(events.contains(&(0, Event::Grabbed)));
    // Home the long way, clear of the posts.
    let (mut ticks, mut fast) = (0, 0.0f32);
    for to in [Vec2::new(0.0, 0.9), base(0)] {
        while sim.goals()[0] == 0 && local(sim.marble(0).at.truncate()).distance(to) > 0.5 {
            let c = toward(&sim, to);
            sim.step(&[c]);
            fast = fast.max(sim.velocity(0).length());
            ticks += 1;
            assert!(ticks < HZ * 12, "never got home");
        }
    }
    assert_eq!(sim.goals(), [1, 0]);
    assert_eq!(sim.hold(1), Hold::Home);
    println!(
        "home in {:.1} s at up to {fast:.1} m/s",
        ticks as f32 / HZ as f32
    );
    assert!(
        (2.0..6.5).contains(&fast),
        "slower than one with nothing: {fast}"
    );
}

/// The first player has the other team's core in the middle of the floor.
fn carrying(players: usize) -> Sim {
    let mut sim = live(Contest::Heist, players);
    for i in 1..players {
        sim.place(i, spot(-5.9 + 0.8 * i as f32, 3.0), Vec3::ZERO);
    }
    sim.place(0, spot(4.6, 0.0), Vec3::ZERO);
    run(&mut sim, 5, &[]);
    assert!(sim.carries(0));
    sim.place_thing(1, on(Vec2::new(1.0, 0.8)) + Vec3::Z * 0.36, Vec3::ZERO);
    sim.place(0, spot(0.0, 0.8), Vec3::ZERO);
    run(&mut sim, 30, &[]);
    assert!(sim.carries(0));
    sim
}

#[test]
fn a_hard_hit_breaks_the_beam_and_a_soft_one_or_a_friend_does_not() {
    let hit = |by: usize, speed: f32| {
        let mut sim = carrying(4);
        let at = local(sim.marble(0).at.truncate());
        sim.place(by, spot(at.x - 1.0, at.y), along(speed, 0.0));
        run(&mut sim, 20, &[]);
        sim.carries(0)
    };
    assert!(!hit(1, 6.5));
    assert!(hit(1, 2.0));
    assert!(hit(2, 6.5));
}

#[test]
fn a_loose_core_goes_home_by_its_teams_touch_or_over_the_edge() {
    let loosened = || {
        let mut sim = carrying(4);
        sim.place(0, spot(-4.5, -2.5), Vec3::ZERO);
        run(&mut sim, 2, &[]);
        assert!(matches!(sim.hold(1), Hold::Loose(_)), "stretched too far");
        sim
    };
    let mut sim = loosened();
    let core = local(sim.things()[1].at.truncate());
    sim.place(1, spot(core.x + 0.7, core.y), Vec3::ZERO);
    let events = run(&mut sim, 3, &[]);
    assert!(events.contains(&(1, Event::Returned)), "{events:?}");
    assert_eq!(sim.hold(1), Hold::Home);

    let mut sim = loosened();
    sim.place_thing(1, on(Vec2::new(0.0, HALF.y + 0.6)), Vec3::ZERO);
    run(&mut sim, 60, &[]);
    assert_eq!(sim.hold(1), Hold::Home);
}

#[test]
fn a_carrier_who_goes_over_the_edge_loses_it_and_comes_back() {
    let mut sim = carrying(2);
    let out = [Command::new(world(Vec2::Y), false)];
    run(&mut sim, HZ * 4, &out);
    assert!(sim.state(0).falls >= 1);
    assert!(!sim.carries(0));
}

#[test]
fn a_match_winds_back_to_the_bit() {
    for contest in [Contest::Heist, Contest::Football] {
        let mut s = Session::new();
        s.act(Action::Mode(Mode::Team(contest)));
        s.act(Action::Pick(Steer::Stick));
        for seat in &mut s.seats {
            seat.bot = true;
        }
        (0..HZ * 20).for_each(|_| drop(s.step()));
        let saved = s.sim.save();
        let mut after = Vec::new();
        for _ in 0..HZ * 10 {
            s.step();
            after.push(s.sim.hash());
        }
        assert!(s.restore(&saved));
        for (i, hash) in after.into_iter().enumerate() {
            s.step();
            assert_eq!(s.sim.hash(), hash, "{contest:?}, tick {i}");
        }
    }
}

#[test]
fn matches_end_with_a_winner_and_both_sides_score() {
    for contest in [Contest::Heist, Contest::Football] {
        let (mut wins, mut goals, mut long) = ([0; 2], [0; 2], 0.0);
        for players in [1, 2, 3, 6, 8] {
            let mut s = Session::with(players);
            s.act(Action::Mode(Mode::Team(contest)));
            s.act(Action::Pick(Steer::Stick));
            assert!(s.seats.len() >= 4 && s.seats.len().is_multiple_of(2));
            for seat in &mut s.seats {
                seat.bot = true;
            }
            // Each match a little different from the first tick.
            s.sim.place(0, spot(-3.0, 0.3 * players as f32), Vec3::ZERO);
            let mut ticks = 0;
            while s.stage == Stage::Play {
                s.step();
                ticks += 1;
                assert!(
                    ticks < HZ * 60 * 8,
                    "{contest:?} with {players} never ended"
                );
            }
            let won = s.bout.clock.winner.expect("a winner");
            for (i, seat) in s.seats.iter().enumerate() {
                assert_eq!(seat.place, Some(usize::from(team(i) != won)));
            }
            let g = s.sim.goals();
            assert!(g[won] > g[1 - won]);
            wins[won] += 1;
            (0..2).for_each(|t| goals[t] += g[t]);
            long += ticks as f32 / HZ as f32;
            println!(
                "{contest:?} {}: {g:?} in {:.0} s",
                s.seats.len(),
                ticks as f32 / HZ as f32
            );
        }
        println!(
            "{contest:?}: wins {wins:?} goals {goals:?} {:.0} s",
            long / 5.0
        );
        assert!(goals.iter().all(|g| *g >= 2), "{contest:?} {goals:?}");
    }
}

#[test]
fn a_ball_rolled_in_softly_is_the_goal_of_whoever_rolled_it() {
    let mut sim = live(Contest::Football, 4);
    for i in [0, 1, 3] {
        sim.place(i, spot(-5.0, i as f32 - 1.5), Vec3::ZERO);
    }
    sim.place_thing(0, on(Vec2::new(5.0, 0.0)) + Vec3::Z * 0.62, Vec3::ZERO);
    sim.place(2, spot(5.0 - 0.62 - MARBLE_R - 0.01, 0.0), Vec3::ZERO);
    let push = Command::new(world(Vec2::new(0.35, 0.0)), false);
    let still = Command::default();
    let events = run(&mut sim, HZ * 4, &[still, still, push, still]);
    let goals: Vec<_> = (events.iter())
        .filter(|(_, e)| matches!(e, Event::Goal(_)))
        .collect();
    assert_eq!(goals, [&(2, Event::Goal(true))]);
}

/// A match of this contest between bots, run to its result.
fn finished(contest: Contest) -> Session {
    let mut s = Session::new();
    s.act(Action::Mode(Mode::Team(contest)));
    s.act(Action::Pick(Steer::Stick));
    s.seats[0].bot = true;
    while s.stage == Stage::Play {
        s.step();
    }
    s.seats[0].bot = false;
    s
}

#[test]
fn nothing_of_a_match_is_left_to_the_next_game() {
    let mut s = finished(Contest::Football);
    // What rolled when it ended lies still behind the result, however long a frame is.
    let size = Vec2::new(1280.0, 720.0);
    s.advance(0.0083, &[], None, size);
    let ball = s.thing(0);
    for _ in 0..20 {
        s.advance(0.0083, &[], None, size);
        assert!(s.thing(0).at.distance(ball.at) < 1e-4);
    }
    s.act(Action::Mode(Mode::Knockout));
    s.act(Action::Pick(Steer::Stick));
    while s.sim.state(0).clock() < 10 {
        s.step();
    }
    s.place(0, Vec3::new(20.0, 0.0, 5.0), Vec3::ZERO);
    for _ in 0..HZ * 2 {
        s.step();
    }
    assert!(s.gremlin(0).is_some(), "out, and with nothing to steer");
}

#[test]
fn a_tick_of_one_arena_is_not_anothers() {
    let mut heist = live(Contest::Heist, 4);
    for other in [
        Sim::pitch(Contest::Football, 4),
        Sim::painting(4),
        Sim::arena(4, Some(1)),
        Sim::fused(4, 1),
    ] {
        assert!(!heist.restore(&other.save()));
    }
    assert!(heist.restore(&live(Contest::Heist, 4).save()));
    let hash = heist.hash();
    heist.settle();
    assert_ne!(heist.hash(), hash);
}

#[test]
fn whoever_has_a_teams_colour_plays_for_it() {
    for colors in [vec![1], vec![1, 2], vec![0, 1], vec![1, 3, 5], vec![0, 4]] {
        let mut s = Session::new();
        s.act(Action::Together);
        s.act(Action::Mode(Mode::Team(Contest::Heist)));
        s.gather(&colors);
        s.act(Action::Go);
        for (who, seat) in s.seats.iter().enumerate().filter(|(_, s)| !s.bot) {
            assert!(seat.color > 1 || team(who) == seat.color, "{colors:?}");
        }
        let people = s.seats.iter().filter(|s| !s.bot).count();
        assert_eq!(people, colors.len());
    }
}

#[test]
fn a_match_nobody_wins_is_a_draw() {
    for contest in [Contest::Heist, Contest::Football] {
        let mut s = Session::with(8);
        s.mode = Mode::Team(contest);
        s.act(Action::Restart);
        let mut ticks = 0;
        while s.stage == Stage::Play {
            s.step();
            ticks += 1;
            assert!(ticks < HZ * 260, "it never ends");
        }
        assert_eq!(s.bout.clock.winner, None);
        assert!(s.seats.iter().all(|x| x.place == Some(0)));
    }
}
