//! Knockout: rounds played by bots from GO to the last marble, and what the arena promises.

use glam::{Vec2, Vec3};
use marbles::arena;
use marbles::bot;
use marbles::course::MARBLE_R;
use marbles::hands::Steer;
use marbles::knockout::{FIRST_TO, LAST};
use marbles::run::{Action, Mode, Session, Stage};
use marbles::sim::{Command, Event, Sim, HZ};

fn bots(sim: &Sim) -> Vec<Command> {
    (0..sim.players()).map(|i| bot::command(sim, i)).collect()
}

struct Round {
    seconds: f32,
    winner: Option<usize>,
    /// Falls someone else is to blame for, and all falls.
    knocked: usize,
    fell: usize,
}

fn round(players: usize, number: u32) -> Round {
    let mut sim = Sim::arena(players, Some(number));
    sim.go();
    let (mut knocked, mut fell) = (0, 0);
    for tick in 1..=HZ * 55 {
        let commands = bots(&sim);
        sim.step(&commands);
        for (_, event) in sim.take_events() {
            if let Event::Out(by) = event {
                fell += 1;
                knocked += usize::from(by.is_some());
            }
        }
        let left: Vec<usize> = (0..players).filter(|i| !sim.state(*i).out).collect();
        if left.len() <= 1 {
            return Round {
                seconds: tick as f32 / HZ as f32,
                winner: left.first().copied(),
                knocked,
                fell,
            };
        }
    }
    panic!("round {number} of {players} never ended");
}

#[test]
fn every_round_ends_and_most_falls_are_someones_doing() {
    for players in [2, 4, 8] {
        let rounds: Vec<Round> = (0..12).map(|n| round(players, n)).collect();
        let sum = |f: &dyn Fn(&Round) -> f32| rounds.iter().map(f).sum::<f32>();
        let (knocked, fell) = (sum(&|r| r.knocked as f32), sum(&|r| r.fell as f32));
        let mean = sum(&|r| r.seconds) / rounds.len() as f32;
        let wins: Vec<usize> = (0..players)
            .map(|i| rounds.iter().filter(|r| r.winner == Some(i)).count())
            .collect();
        println!("{players}: {mean:.0} s a round, {knocked} of {fell} knocked off, wins {wins:?}");
        assert!(knocked > fell * 0.5, "{players}: {knocked} of {fell}");
        assert!((10.0..42.0).contains(&mean), "{players}: {mean} s");
    }
}

#[test]
fn a_burst_throws_the_other_marble_and_takes_the_blame() {
    let mut sim = Sim::arena(2, Some(0));
    let z = arena::TOP + MARBLE_R;
    // The attacker winds up two metres behind a marble near the rim, on a line clear of posts.
    sim.place(0, Vec3::new(2.6, 0.0, z), Vec3::ZERO);
    sim.place(1, Vec3::new(4.6, 0.0, z), Vec3::ZERO);
    for tick in 0..HZ * 4 {
        let hold = tick < 45;
        let push = if tick < 50 { Vec2::X * 0.3 } else { Vec2::ZERO };
        sim.step(&[Command::new(push, hold), Command::default()]);
    }
    let outs: Vec<_> = (sim.take_events().into_iter())
        .filter(|(_, e)| matches!(e, Event::Out(_)))
        .collect();
    assert_eq!(outs.first(), Some(&(1, Event::Out(Some(0)))), "{outs:?}");
    assert!(sim.state(1).gone());
    assert!(!sim.state(0).out, "the attacker stops short of the edge");
}

#[test]
fn the_floor_is_smooth_and_falls_when_it_says() {
    let mut sim = Sim::arena(1, Some(0));
    let z = arena::TOP + MARBLE_R;
    for way in [Vec2::X, Vec2::Y, Vec2::new(0.6, 0.8)] {
        let from = -way * 4.0 + way.perp() * 0.31;
        sim.place(0, from.extend(z), way.extend(0.0) * 6.0);
        for _ in 0..50 {
            sim.step(&[]);
            let at = sim.marble(0).at;
            if arena::posts().any(|p| p.middle().distance(at.truncate()) < 1.0) {
                break;
            }
            assert!((at.z - z).abs() < 0.01, "kicked to {at} going {way}");
        }
    }
    // A marble at rest stays until the very tick its tile goes.
    let mut sim = Sim::arena(1, Some(5));
    sim.go();
    let tile = arena::under(sim.marble(0).at.truncate()).unwrap();
    while sim.tile_left(tile) > 1 {
        sim.step(&[]);
        assert!(sim.marble(0).at.z > z - 0.01);
    }
    for _ in 0..HZ {
        sim.step(&[]);
    }
    assert!(sim.state(0).out);
}

#[test]
fn rolling_about_before_a_round_costs_nothing() {
    let mut sim = Sim::arena(2, None);
    sim.go();
    sim.place(0, Vec3::new(9.0, 0.0, arena::TOP), Vec3::ZERO);
    for _ in 0..HZ * 30 {
        sim.step(&[]);
    }
    assert!(!sim.state(0).out && !sim.state(0).falling());
    assert_eq!(sim.state(0).falls, 1);
    assert!(
        sim.marble(0).at.z > arena::TOP,
        "back, on a floor still whole"
    );
}

#[test]
fn a_round_can_be_wound_back_over_falling_tiles() {
    let mut sim = Sim::arena(6, Some(2));
    sim.go();
    let run = |sim: &mut Sim, seconds: u32| {
        for _ in 0..HZ * seconds {
            let commands = bots(sim);
            sim.step(&commands);
        }
        sim.hash()
    };
    run(&mut sim, 9);
    let saved = sim.save();
    let after = run(&mut sim, 12);
    let mut again = Sim::arena(6, Some(2));
    assert!(again.restore(&saved));
    assert_eq!(run(&mut again, 12), after);
    // And the sim that ran on goes back too, though its floor has changed since.
    assert!(sim.restore(&saved));
    assert_eq!(run(&mut sim, 12), after);
    assert!(!Sim::with(6).restore(&saved), "a course is no arena");
}

#[test]
fn a_match_goes_to_whoever_first_leads_at_ten() {
    let mut s = Session::new();
    s.act(Action::Mode(Mode::Knockout));
    s.act(Action::Pick(Steer::Stick));
    assert_eq!(s.seats.iter().filter(|s| s.bot).count(), 3);
    let (mut round, mut before) = (s.bout.round, s.bout.scores.clone());
    for _ in 0..HZ * 60 * 15 {
        s.step();
        if s.stage == Stage::Done {
            break;
        }
        if s.bout.round != round {
            // A round is worth its last marble and at most one for each that fell.
            let won: u32 = s.bout.scores.iter().sum::<u32>() - before.iter().sum::<u32>();
            assert!(won <= LAST + 3, "{won}");
            (round, before) = (s.bout.round, s.bout.scores.clone());
        }
    }
    assert_eq!(s.stage, Stage::Done);
    let best = s.bout.champion().unwrap();
    assert!(s.bout.scores[best] >= FIRST_TO);
    assert_eq!(s.seats[best].place, Some(0));
    assert_eq!(s.seats.iter().filter(|s| s.place == Some(0)).count(), 1);

    // The arena stands still behind the result, so its winner stays on it.
    let (hash, last) = (s.sim.hash(), s.seats[best].word.clone());
    for _ in 0..HZ * 40 {
        s.step();
    }
    assert_eq!((s.sim.hash(), s.seats[best].word.clone()), (hash, last));

    // Again is a new match with the same company, and the menu leaves it.
    s.act(Action::Restart);
    assert_eq!((s.stage, s.seats.len()), (Stage::Play, 4));
    assert!(s.bout.scores.iter().all(|n| *n == 0));
    s.act(Action::Menu);
    assert_eq!((s.stage, s.seats.len()), (Stage::Choose, 1));
}
