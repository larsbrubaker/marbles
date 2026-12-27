//! Knockout: rounds played by bots from GO to the last marble, and what the arena promises.

use glam::{Vec2, Vec3};
use marbles::arena;
use marbles::bot;
use marbles::course::MARBLE_R;
use marbles::gremlin::{Trick, SLICK, WOUND};
use marbles::hands::Steer;
use marbles::knockout::{FIRST_TO, LAST};
use marbles::mode::Mode;
use marbles::run::{Action, Session, Stage};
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

/// A round where player 1 is already out, its gremlin rested, holding `first`.
fn haunted(first: Trick) -> Sim {
    let players = 2 + first as usize;
    let mut sim = Sim::arena(players + 1, Some(4));
    sim.go();
    let ghost = players;
    sim.place(ghost, Vec3::new(8.0, 0.0, arena::TOP), Vec3::ZERO);
    for _ in 0..HZ * 3 {
        sim.step(&[]);
    }
    // Each starts with its own trick; the others follow in turn.
    while sim.gremlin(ghost).unwrap().trick != first || !sim.gremlin(ghost).unwrap().is_ready() {
        let ready = sim.gremlin(ghost).unwrap().is_ready();
        let mut hands = vec![Command::default(); players + 1];
        hands[ghost].button = ready;
        sim.step(&hands);
    }
    sim.take_events();
    sim
}

/// Holds the ghost's stick over `at` until it is there, then presses once.
fn strike(sim: &mut Sim, at: Vec2) {
    let ghost = sim.players() - 1;
    let mut hands = vec![Command::default(); sim.players()];
    loop {
        let left = at - sim.gremlin(ghost).unwrap().at;
        if left.length() < 0.15 {
            break;
        }
        hands[ghost] = Command::new(left * 2.0, false);
        sim.step(&hands);
    }
    hands[ghost] = Command::new(Vec2::ZERO, true);
    sim.step(&hands);
    sim.step(&[]);
}

fn outs(sim: &mut Sim) -> Vec<(usize, Event)> {
    let all = sim.take_events().into_iter();
    all.filter(|(_, e)| matches!(e, Event::Out(_))).collect()
}

#[test]
fn a_bump_throws_marbles_and_scores() {
    let mut sim = haunted(Trick::Bump);
    let ghost = sim.players() - 1;
    let z = arena::TOP + MARBLE_R;
    let rim = Vec3::new(4.0, 0.0, z);
    sim.place(0, rim, Vec3::ZERO);
    strike(&mut sim, rim.truncate() - Vec2::X * 0.4);
    assert!(sim.velocity(0).x > 2.5, "{}", sim.velocity(0));
    for _ in 0..HZ * 2 {
        sim.step(&[]);
    }
    assert_eq!(outs(&mut sim).first(), Some(&(0, Event::Out(Some(ghost)))));
    // Then it rests, and holds the next trick.
    let g = *sim.gremlin(ghost).unwrap();
    assert_eq!(g.trick, Trick::Grease);
    assert!(!g.is_ready());
}

#[test]
fn grease_takes_the_grip_and_dries() {
    let mut sim = haunted(Trick::Grease);
    let z = arena::TOP + MARBLE_R;
    let spot = Vec2::new(0.0, 0.0);
    let speed_there = |sim: &mut Sim| {
        sim.place(0, spot.extend(z), Vec3::ZERO);
        for _ in 0..15 {
            sim.step(&[Command::new(Vec2::X, false)]);
        }
        sim.velocity(0).x
    };
    let dry = speed_there(&mut sim);
    strike(&mut sim, spot);
    assert!(speed_there(&mut sim) < dry * 0.4);
    for _ in 0..SLICK {
        sim.step(&[]);
    }
    assert!(sim.patches().next().is_none());
    assert!((speed_there(&mut sim) - dry).abs() < 0.05);
}

#[test]
fn a_dropped_tile_falls_early_warned_and_blamed() {
    let mut sim = haunted(Trick::Drop);
    let ghost = sim.players() - 1;
    let z = arena::TOP + MARBLE_R;
    let tile = arena::Tile { q: 1, r: 0 };
    sim.place(0, tile.middle().extend(z), Vec3::ZERO);
    let before = sim.tile_left(tile);
    strike(&mut sim, tile.middle());
    let left = sim.tile_left(tile);
    assert!((30..arena::WARNING as i32).contains(&left) && left < before);
    // Wound back and played again it falls the same.
    let saved = sim.save();
    let run = |sim: &mut Sim| {
        for _ in 0..HZ * 2 {
            sim.step(&[]);
        }
        (sim.hash(), outs(sim))
    };
    let first = run(&mut sim);
    assert_eq!(first.1.first(), Some(&(0, Event::Out(Some(ghost)))));
    assert!(sim.restore(&saved));
    assert_eq!(run(&mut sim), first);
}

#[test]
fn a_hole_is_its_makers_doing_later_too_but_a_shove_into_it_is_the_shovers() {
    for shoved in [false, true] {
        let mut sim = haunted(Trick::Drop);
        let ghost = sim.players() - 1;
        let z = arena::TOP + MARBLE_R;
        let tile = arena::Tile { q: 1, r: 0 };
        strike(&mut sim, tile.middle());
        while sim.tile_left(tile) > -30 {
            sim.step(&[]);
        }
        let from = tile.middle() - Vec2::X * 1.1;
        sim.take_events();
        sim.place(0, from.extend(z), Vec3::X * 2.0);
        if shoved {
            sim.place(1, from.extend(z) - Vec3::X * 0.75, Vec3::X * 6.0);
        }
        for _ in 0..HZ * 2 {
            sim.step(&[]);
        }
        let by = if shoved { 1 } else { ghost };
        let fell = outs(&mut sim).into_iter().find(|(who, _)| *who == 0);
        assert_eq!(fell, Some((0, Event::Out(Some(by)))));
    }
}

#[test]
fn a_bump_takes_no_credit_for_a_marble_already_over_the_edge() {
    let mut sim = haunted(Trick::Bump);
    let at = Vec2::new(5.9, 0.0);
    sim.place(1, Vec3::new(5.0, 0.0, arena::TOP + MARBLE_R), Vec3::ZERO);
    let ghost = sim.players() - 1;
    let mut hands = vec![Command::default(); sim.players()];
    while sim.gremlin(ghost).unwrap().at.distance(at) > 0.15 {
        hands[ghost] = Command::new((at - sim.gremlin(ghost).unwrap().at) * 2.0, false);
        sim.step(&hands);
    }
    sim.take_events();
    sim.place(0, Vec3::new(6.4, 0.0, arena::TOP - 0.2), Vec3::ZERO);
    hands[ghost] = Command::new(Vec2::ZERO, true);
    for _ in 0..HZ * 2 {
        sim.step(&hands);
    }
    let fell = outs(&mut sim).into_iter().find(|(who, _)| *who == 0);
    assert_eq!(fell, Some((0, Event::Out(None))));
}

#[test]
fn a_crab_nips_whoever_it_reaches_then_runs_down() {
    let mut sim = haunted(Trick::Crab);
    let ghost = sim.players() - 1;
    let z = arena::TOP + MARBLE_R;
    strike(&mut sim, Vec2::ZERO);
    assert_eq!(sim.crabs().count(), 1);
    // Beside it, where only the crab could move it.
    let side = Vec2::new(1.0, -1.0).normalize();
    sim.place(0, (side * 1.1).extend(z), Vec3::ZERO);
    let saved = sim.save();
    let run = |sim: &mut Sim| {
        let mut fastest = 0.0f32;
        for _ in 0..HZ * 2 {
            sim.step(&[]);
            fastest = fastest.max(sim.velocity(0).truncate().length());
        }
        (sim.hash(), fastest)
    };
    let first = run(&mut sim);
    assert!(first.1 > 2.0, "{}", first.1);
    // Wound back and played again it does the same.
    assert!(sim.restore(&saved));
    assert_eq!(run(&mut sim), first);
    // A fall soon after a nip is the gremlin's doing.
    assert!(sim.restore(&saved));
    sim.take_events();
    while !sim
        .take_events()
        .iter()
        .any(|(who, e)| *who == 0 && matches!(e, Event::Bumped(_)))
    {
        sim.step(&[]);
    }
    sim.place(0, Vec3::new(8.0, 0.0, arena::TOP), Vec3::ZERO);
    for _ in 0..HZ * 2 {
        sim.step(&[]);
    }
    let fell = outs(&mut sim).into_iter().find(|(who, _)| *who == 0);
    assert_eq!(fell, Some((0, Event::Out(Some(ghost)))));

    let mut sim = haunted(Trick::Crab);
    strike(&mut sim, Vec2::ZERO);
    for _ in 0..WOUND {
        sim.step(&[]);
    }
    assert_eq!(sim.crabs().count(), 0);
}

#[test]
fn a_crab_let_go_past_the_edge_lands_on_the_floor() {
    let mut sim = haunted(Trick::Crab);
    strike(&mut sim, Vec2::new(6.0, 0.0));
    for _ in 0..HZ {
        sim.step(&[]);
    }
    assert_eq!(sim.crabs().count(), 1);
}

#[test]
fn a_bell_moves_nothing() {
    let mut sim = haunted(Trick::Bell);
    let before: Vec<Vec3> = (0..2).map(|i| sim.marble(i).at).collect();
    let ghost = sim.players() - 1;
    let mut hands = vec![Command::default(); sim.players()];
    hands[ghost].button = true;
    sim.step(&hands);
    let rang = |(_, e): &(usize, Event)| matches!(e, Event::Trick(Trick::Bell, _));
    assert!(sim.take_events().iter().any(rang));
    for (i, was) in before.iter().enumerate() {
        assert!(sim.marble(i).at.distance(*was) < 0.02);
    }
}

#[test]
fn a_won_round_calls_off_the_tiles_still_to_drop() {
    let mut sim = haunted(Trick::Drop);
    let tile = arena::Tile { q: 1, r: 0 };
    let before = sim.tile_left(tile);
    strike(&mut sim, tile.middle());
    assert!(sim.tile_left(tile) < before / 2);
    sim.settle();
    assert!(sim.tile_left(tile) > before / 2);
}

/// Bots alone with a gremlin that drops the middle, where they used to run for safety.
#[test]
fn bots_keep_out_of_a_hole_in_the_middle() {
    let (mut seconds, mut falls, mut alone) = (0.0, 0, 0);
    let rounds = 8;
    for n in 0..rounds {
        let (players, ghost) = (4, 3);
        let mut sim = Sim::arena(players, Some(n));
        sim.go();
        sim.place(ghost, Vec3::new(8.0, 0.0, arena::TOP), Vec3::ZERO);
        while (0..players).filter(|i| !sim.state(*i).out).count() > 1 {
            let mut hands: Vec<Command> = (0..players).map(|i| bot::command(&sim, i)).collect();
            if let Some(g) = sim.gremlin(ghost) {
                let near = g.at.length() < 0.6;
                hands[ghost] = Command::new(-g.at * 3.0, near && g.is_ready());
            }
            sim.step(&hands);
            seconds += 1.0 / HZ as f32;
            for (_, e) in outs(&mut sim).into_iter().filter(|(who, _)| *who != ghost) {
                falls += 1;
                // Shoved in by another is fair play; the gremlin has the ones who rolled in.
                alone += u32::from(e == Event::Out(Some(ghost)));
            }
        }
    }
    let mean = seconds / rounds as f32;
    println!("{mean:.0} s a round, {alone} of {falls} rolled in");
    assert!(mean > 18.0, "{mean} s a round");
    assert!(alone * 3 < falls, "{alone} of {falls} rolled in");
}

#[test]
fn a_round_that_has_begun_is_not_one_that_has_not() {
    let hash = |go: bool, round: u32| {
        let mut sim = Sim::arena(2, Some(round));
        if go {
            sim.go();
        }
        sim.hash()
    };
    assert_ne!(hash(true, 0), hash(false, 0));
    assert_ne!(hash(false, 1), hash(false, 0));
}
