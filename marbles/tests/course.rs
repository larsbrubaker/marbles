//! The courses can be rolled: joints do not kick the marble, every way round reaches the finish,
//! a fall comes back, and the same commands always give the same run.

use glam::{Vec2, Vec3};
use marbles::course::{Line, Map, Toy, MARBLE_R};
use marbles::sim::{Command, Event, Sim, HZ};

/// Steers through `path` in turn, waiting for a platform it has to ride.
struct Bot {
    map: Map,
    path: Line,
    next: usize,
}

impl Bot {
    /// Each point is x, y and the speed to pass it at.
    fn new(map: Map, path: Line) -> Bot {
        Bot { map, path, next: 0 }
    }

    fn command(&mut self, sim: &Sim, who: usize) -> Command {
        let at = sim.marble(who).at.truncate();
        let (x, y, speed) = self.path[self.next.min(self.path.len() - 1)];
        let mut to = Vec2::new(x, y) - at;
        if to.length() < 0.6 && self.next + 1 < self.path.len() {
            self.next += 1;
        }
        // It rides in the platform's middle, and gets on and off only where that waits.
        let mut speed = speed;
        if let Some(on) = self.ride(sim, at) {
            to = on;
            speed = speed.min(to.length() * 3.0);
        }
        let want = to.normalize_or_zero() * speed;
        let v = sim.velocity(who).truncate();
        // Cancels the drag, then closes on the wanted speed.
        Command::new((want * 1.2 + (want - v) * 6.0) / 9.0, false)
    }

    /// Takes up its line where it passes nearest a checkpoint.
    fn again(&mut self, checkpoint: usize) {
        let home = self.map.course().checkpoints[checkpoint].at.truncate();
        let far = |i: &usize| Vec2::new(self.path[*i].0, self.path[*i].1).distance(home);
        let near = (0..self.path.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        self.next = near.unwrap_or(0);
    }

    /// Where to go instead, waiting for a platform that lies on the way or riding on it.
    fn ride(&self, sim: &Sim, at: Vec2) -> Option<Vec2> {
        let course = self.map.course();
        for (toy, now) in course.toys.iter().zip(sim.toys()) {
            let Toy::Shuttle { a, b, half, .. } = *toy else {
                continue;
            };
            let (a, b, now) = (a.truncate(), b.truncate(), now.at.truncate());
            let aboard = (at - now).abs().cmplt(half).all();
            let is_next = |p: Vec2| {
                let (x, y, _) = self.path[self.next.min(self.path.len() - 1)];
                Vec2::new(x, y).distance(p) < 0.1
            };
            if aboard && now.distance(b) > 0.02 {
                return Some(now - at);
            }
            // Only just come, so there is time to get on.
            let soon = toy.pose(sim.state(0).tick + 45).at.truncate();
            if is_next(a) && !aboard && now.distance(a).max(soon.distance(a)) > 0.02 {
                return Some(Vec2::ZERO);
            }
        }
        None
    }
}

fn play(map: Map, path: Line, seconds: u32) -> (Sim, Vec<Command>, Vec<Event>) {
    let mut sim = Sim::on(map, 1);
    let mut bot = Bot::new(map, path);
    let (mut commands, mut events) = (Vec::new(), Vec::new());
    for _ in 0..seconds * HZ {
        let c = bot.command(&sim, 0);
        sim.step(&[c]);
        commands.push(c);
        events.extend(sim.take_events().into_iter().map(|(_, e)| e));
        if std::env::var_os("TRACE").is_some() && sim.state(0).tick.is_multiple_of(10) {
            let s = sim.state(0);
            eprintln!(
                "{} {:.2} v {:.2} next {} ground {} falls {}",
                s.tick,
                sim.marble(0).at,
                sim.velocity(0).length(),
                bot.next,
                s.grounded,
                s.falls
            );
        }
        if sim.state(0).finished.is_some() {
            break;
        }
    }
    (sim, commands, events)
}

#[test]
fn every_line_of_every_course_reaches_the_finish() {
    let mut wrong = Vec::new();
    for map in Map::ALL {
        let course = map.course();
        for (i, line) in course.lines.iter().enumerate() {
            let (sim, _, events) = play(map, line, 90);
            let state = sim.state(0);
            let seconds = state.clock() as f32 / HZ as f32;
            let at = sim.marble(0).at;
            let said = format!("{map:?} line {i}: {seconds:.1} s, {state:?} at {at}");
            eprintln!("{said}");
            let done = state.finished.is_some() && events.contains(&Event::Finish);
            // Any way round passes the last checkpoint.
            if !done || state.falls > 0 || state.checkpoint != course.checkpoints.len() - 1 {
                wrong.push(said);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Rolls straight across a joint with no hand on the controls.
fn coast(from: Vec3, velocity: Vec3, ticks: u32) -> (f32, f32, Vec3) {
    let mut sim = Sim::new();
    sim.place(0, from + Vec3::Z * MARBLE_R, velocity);
    let across = velocity.truncate().perp().normalize();
    let (mut high, mut wide) = (0.0f32, 0.0f32);
    for _ in 0..ticks {
        sim.step(&[Command::default()]);
        let at = sim.marble(0).at;
        high = high.max(at.z - from.z - MARBLE_R);
        wide = wide.max((at - from).truncate().dot(across).abs());
    }
    (high, wide, sim.velocity(0))
}

#[test]
fn joints_do_not_kick_the_marble() {
    let cases = [
        (
            "deck to deck",
            Vec3::new(11.5, 0.3, 6.0),
            Vec3::new(5.0, 0.0, 0.0),
            40,
        ),
        (
            "far deck to landing",
            Vec3::new(15.5, 15.0, 5.0),
            Vec3::new(-5.0, 0.0, 0.0),
            40,
        ),
        (
            "start to ramp",
            Vec3::new(1.5, 0.3, 8.0),
            Vec3::new(4.0, 0.0, 0.0),
            60,
        ),
        (
            "ramp to corner",
            Vec3::new(6.0, 0.3, 7.0),
            Vec3::new(4.0, 0.0, -1.333),
            60,
        ),
        (
            "bridge",
            Vec3::new(-6.2, 12.6, 2.3),
            Vec3::new(0.0, -4.0, 0.0),
            120,
        ),
    ];
    for (name, from, velocity, ticks) in cases {
        let (high, wide, after) = coast(from, velocity, ticks);
        eprintln!("{name}: up {high:.4} m, sideways {wide:.4} m, after {after:.2}");
        assert!(high < 0.006, "{name} threw the marble up {high} m");
        assert!(wide < 0.02, "{name} pushed the marble {wide} m sideways");
        assert!(
            after.truncate().dot(velocity.truncate().normalize()) > 0.0,
            "{name} stopped the marble"
        );
    }
}

#[test]
fn a_fall_comes_back_to_the_last_checkpoint() {
    let mut sim = Sim::new();
    sim.place(0, Vec3::new(11.0, 0.0, 6.0 + MARBLE_R), Vec3::ZERO);
    for _ in 0..10 {
        sim.step(&[Command::default()]);
    }
    assert_eq!(sim.state(0).checkpoint, 1);
    sim.place(0, Vec3::new(13.0, 5.0, 6.0), Vec3::ZERO);
    let mut events = Vec::new();
    for _ in 0..150 {
        sim.step(&[Command::default()]);
        events.extend(sim.take_events().into_iter().map(|(_, e)| e));
    }
    assert!(events.contains(&Event::Fell) && events.contains(&Event::Back));
    let home = Map::Timber.course().checkpoints[1].at;
    assert!(
        (sim.marble(0).at - home).length() < 0.5,
        "{}",
        sim.marble(0).at
    );
    assert_eq!(sim.state(0).falls, 1);
}

#[test]
fn holding_brakes_and_letting_go_bursts() {
    let mut sim = Sim::new();
    let east = Command::new(Vec2::X, false);
    for _ in 0..30 {
        sim.step(&[east]);
    }
    let rolling = sim.velocity(0).length();
    let hold = Command::new(Vec2::X, true);
    for _ in 0..40 {
        sim.step(&[hold]);
    }
    assert!(sim.velocity(0).length() < 0.1, "stopped, from {rolling}");
    sim.step(&[east]);
    let burst = sim.velocity(0).length();
    assert!(burst > 5.5, "{burst}");
    // The road does not take it back.
    sim.step(&[east]);
    sim.step(&[east]);
    assert!(sim.velocity(0).length() > burst - 0.3);
}

#[test]
fn the_same_commands_give_the_same_run() {
    let (sim, commands, _) = play(Map::Timber, Map::Timber.course().lines[0], 60);
    let mut again = Sim::new();
    let half = commands.len() / 2;
    commands[..half].iter().for_each(|c| again.step(&[*c]));
    let saved = again.save();
    commands[half..].iter().for_each(|c| again.step(&[*c]));
    assert_eq!(again.hash(), sim.hash(), "a second run");
    assert_eq!(again.state(0), sim.state(0));
    // Back to the middle, and forward again.
    assert!(again.restore(&saved));
    commands[half..].iter().for_each(|c| again.step(&[*c]));
    assert_eq!(again.hash(), sim.hash(), "a run replayed from the middle");
    assert_eq!(again.state(0), sim.state(0));
}

#[test]
fn four_marbles_race_and_the_race_can_be_wound_back() {
    let mut sim = Sim::with(4);
    let lines = &Map::Timber.course().lines;
    let mut bots: Vec<Bot> = (0..4)
        .map(|i| Bot::new(Map::Timber, lines[i % 2]))
        .collect();
    let mut commands = Vec::new();
    for _ in 0..40 * HZ {
        let c: Vec<Command> = (0..4).map(|i| bots[i].command(&sim, i)).collect();
        sim.step(&c);
        commands.push(c);
    }
    for i in 0..4 {
        assert!(
            sim.state(i).checkpoint >= 2,
            "marble {i}: {:?}",
            sim.state(i)
        );
    }
    let mut again = Sim::with(4);
    let half = commands.len() / 2;
    commands[..half].iter().for_each(|c| again.step(c));
    let saved = again.save();
    commands[half..].iter().for_each(|c| again.step(c));
    assert_eq!(again.hash(), sim.hash());
    assert!(again.restore(&saved));
    commands[half..].iter().for_each(|c| again.step(c));
    assert_eq!(again.hash(), sim.hash());
}

#[test]
fn a_flipper_bats_up_its_table_and_stays_on_it() {
    for map in Map::ALL {
        let course = map.course();
        for toy in &course.toys {
            let Toy::Flipper { at, long, .. } = *toy else {
                continue;
            };
            let tip = |tick: u32| {
                let pose = toy.pose(tick);
                pose.at + pose.turn * Vec3::X * long
            };
            let on = |at: Vec3| {
                let mut roads = course.roads.iter();
                let near = |r: &marbles::course::Road| r.nearest(at.truncate());
                roads.any(|r| near(r).truncate().distance(at.truncate()) < 0.01)
            };
            for tick in 0..400 {
                assert!(on(tip(tick)), "{map:?}: {at} reaches off its table");
            }
            // At its quickest it carries a marble toward where the table is higher.
            let fast = |t: u32| tip(t + 1) - tip(t);
            let quick = (0..400).max_by(|a, b| fast(*a).length().total_cmp(&fast(*b).length()));
            let way = fast(quick.unwrap()).truncate().normalize();
            let table = course.roads.iter().find(|r| {
                r.kind == marbles::course::Kind::Ramp
                    && r.nearest(at.truncate()).distance(at) < 0.01
            });
            let table = table.unwrap();
            let up = (table.a - table.b).truncate().normalize();
            assert!(way.dot(up) > 0.3, "{map:?}: {at} bats {way}, up is {up}");
        }
    }
}

#[test]
fn nobody_comes_back_under_a_toy() {
    for map in Map::ALL {
        let course = map.course();
        for c in &course.checkpoints {
            for toy in &course.toys {
                if let Toy::Sweeper { at, arm, .. } = *toy {
                    let far = c.at.distance(at);
                    assert!(far > arm + 2.0 * MARBLE_R, "{map:?}: {} is {far} off", c.at);
                }
            }
        }
    }
}

#[test]
fn a_tick_of_one_course_is_not_another_courses() {
    let mut sim = Sim::on(Map::Tin, 1);
    let before = sim.hash();
    assert!(!sim.restore(&Sim::on(Map::Timber, 1).save()));
    assert_eq!(sim.hash(), before);
}

#[test]
fn whoever_has_finished_is_out_of_the_way_of_the_rest() {
    for map in Map::ALL {
        for many in [6, 8] {
            let lines = &map.course().lines;
            let mut sim = Sim::on(map, many);
            let mut bots: Vec<Bot> = (0..many).map(|_| Bot::new(map, lines[0])).collect();
            let done = |sim: &Sim| {
                (0..many)
                    .filter(|i| sim.state(*i).finished.is_some())
                    .count()
            };
            for _ in 0..120 * HZ {
                let c: Vec<Command> = (0..many).map(|i| bots[i].command(&sim, i)).collect();
                sim.step(&c);
                // One that fell starts its line again from where it is put.
                for (i, bot) in bots.iter_mut().enumerate() {
                    if sim.state(i).falling() {
                        bot.again(sim.state(i).checkpoint);
                    }
                }
                if done(&sim) == many {
                    break;
                }
            }
            eprintln!("{map:?}, {many}: {} s", sim.state(0).tick / HZ);
            assert_eq!(done(&sim), many, "{map:?} of {many}");
        }
    }
}
