//! Timber Run can be rolled: its joints do not kick the marble, both ways round reach the
//! finish, a fall comes back, and the same commands always give the same run.

use glam::{Vec2, Vec3};
use marbles::course::{self, MARBLE_R};
use marbles::sim::{Command, Event, Sim, HZ};

/// Steers through `path` in turn; presses the button when asked to. Returns the commands used.
struct Bot {
    path: Vec<(f32, f32, f32)>,
    next: usize,
}

impl Bot {
    /// Each point is x, y and the speed to pass it at.
    fn new(path: &[(f32, f32, f32)]) -> Bot {
        Bot {
            path: path.to_vec(),
            next: 0,
        }
    }

    fn command(&mut self, sim: &Sim, who: usize) -> Command {
        let at = sim.marble(who).at.truncate();
        let (x, y, speed) = self.path[self.next.min(self.path.len() - 1)];
        let to = Vec2::new(x, y) - at;
        if to.length() < 0.6 && self.next + 1 < self.path.len() {
            self.next += 1;
        }
        let want = to.normalize_or_zero() * speed;
        let v = sim.velocity(who).truncate();
        // Cancels the drag, then closes on the wanted speed.
        Command::new((want * 1.2 + (want - v) * 6.0) / 9.0, false)
    }
}

const SAFE: &[(f32, f32, f32)] = &[
    (2.0, 0.0, 3.0),
    (9.0, 0.0, 4.5),
    (16.3, 0.0, 3.0),
    (16.5, 11.5, 4.0),
    (16.0, 14.6, 2.5),
    (12.6, 15.3, 3.0),
];
const PLANK: &[(f32, f32, f32)] = &[
    (2.0, 0.0, 3.0),
    (9.0, 0.0, 3.0),
    (11.0, 0.6, 1.2),
    (11.0, 2.5, 1.5),
    (11.0, 7.0, 2.2),
    (11.0, 12.2, 2.2),
    (12.6, 15.3, 3.0),
];
const REST: &[(f32, f32, f32)] = &[
    (9.2, 15.2, 3.0),
    (8.0, 14.0, 2.5),
    (6.6, 14.0, 2.0),
    (5.8, 13.2, 1.5),
    (4.6, 13.1, 1.5),
    (3.4, 14.0, 2.0),
    (1.0, 14.0, 5.0),
    (-3.0, 14.0, 7.5),
    (-5.6, 14.0, 2.0),
    (-6.2, 12.4, 2.0),
    (-6.2, 4.6, 3.0),
    (-6.2, -0.5, 3.0),
];

fn play(path: &[(f32, f32, f32)], seconds: u32) -> (Sim, Vec<Command>, Vec<Event>) {
    let mut sim = Sim::new();
    let mut bot = Bot::new(path);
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

fn both(first: &[(f32, f32, f32)]) -> Vec<(f32, f32, f32)> {
    first.iter().chain(REST).copied().collect()
}

#[test]
fn the_safe_road_reaches_the_finish() {
    let (sim, _, events) = play(&both(SAFE), 60);
    assert!(
        sim.state(0).finished.is_some(),
        "{:?} at {}",
        sim.state(0),
        sim.marble(0).at
    );
    assert_eq!(sim.state(0).falls, 0);
    assert_eq!(sim.state(0).checkpoint, course::checkpoints().len() - 1);
    assert!(events.contains(&Event::Finish));
    eprintln!(
        "safe road: {:.1} s",
        sim.state(0).clock() as f32 / HZ as f32
    );
}

#[test]
fn the_plank_reaches_the_finish() {
    let (sim, _, _) = play(&both(PLANK), 60);
    assert!(
        sim.state(0).finished.is_some(),
        "{:?} at {}",
        sim.state(0),
        sim.marble(0).at
    );
    assert_eq!(sim.state(0).falls, 0);
    eprintln!("plank: {:.1} s", sim.state(0).clock() as f32 / HZ as f32);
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
    let home = course::checkpoints()[1].at;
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
    let (sim, commands, _) = play(&both(SAFE), 60);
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
    let mut bots: Vec<Bot> = [SAFE, PLANK, SAFE, PLANK]
        .iter()
        .map(|p| Bot::new(&both(p)))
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
