//! Every level can be rolled to its finish by a marble that only follows the middle of the way.

mod bot;

use glam::Vec2;
use marbles::course::{Kind, Toy};
use marbles::level::Level;
use marbles::levels;
use marbles::sim::{Command, Sim, HZ};

#[test]
fn every_level_reaches_its_finish_without_a_fall() {
    let mut wrong = Vec::new();
    for n in 0..levels::many() {
        let level = levels::get(n);
        let (sim, _, _) = bot::play(&level.course, level.course.lines[0], 600);
        let s = sim.state(0);
        let last = level.course.checkpoints.len() - 1;
        let said = format!(
            "{n} {}: {:.0} m, {} s, falls {}, checkpoint {} of {last}, at {}",
            level.name,
            level.long(),
            s.clock() / HZ,
            s.falls,
            s.checkpoint,
            sim.marble(0).at
        );
        println!("{said}");
        if s.finished.is_none() || s.falls > 0 || s.checkpoint != last {
            wrong.push(said);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Leaning on the rail all the way down, a marble neither falls nor sticks.
#[test]
fn a_marble_that_hugs_the_rail_gets_down() {
    let text = "name Hug\nworld timber\nroad 7 0.8\nbridge 7 0.8\nroad 6 0.6\ntable 11 1\n\
                bridge 6 0.5\nrest\nbridge 6 0.5\nrest\nglass 6 0.4\nbridge 6 0.5\nroad 5 0.5\n\
                bare 5 0.4\nroad 5 0.5\ncut 6 0.6\nbridge 6 0.5\n";
    let level: &'static Level = Box::leak(Box::new(Level::read(text).expect("a level")));
    for lean in [-0.6, -0.3, -0.1, 0.1, 0.3, 0.6f32] {
        for hard in [0.25, 0.6] {
            let mut sim = Sim::along(&level.course, 1);
            for _ in 0..HZ * 120 {
                let at = sim.marble(0).at;
                let leans = level.course.under(at).is_some_and(|r| {
                    let meant = r.kind != Kind::Deck && r.kind != Kind::Plank && r.width != 2.2;
                    // A table's foot is closed but for its middle.
                    meant && (r.width < 6.0 || at.y > r.b.y + 2.5)
                });
                let home = if leans { lean } else { -at.x * 1.2 };
                let v = sim.velocity(0);
                sim.step(&[Command::new(Vec2::new(home - v.x * 0.1, -hard), false)]);
                assert_eq!(sim.state(0).falls, 0, "lean {lean} push {hard} at {at}");
                if sim.state(0).finished.is_some() {
                    break;
                }
            }
            let at = sim.marble(0).at;
            assert!(
                sim.state(0).finished.is_some(),
                "stuck: lean {lean} push {hard} at {at}, checkpoint {} of {:?}",
                sim.state(0).checkpoint,
                level
                    .course
                    .checkpoints
                    .iter()
                    .map(|c| c.at.y)
                    .collect::<Vec<_>>()
            );
        }
    }
}

/// What a flipper's angle is worked out with must give these bits on every machine and build.
#[test]
fn a_tables_flippers_rest_at_the_same_angle_everywhere() {
    let text = "name Bat\nworld flipper\nroad 5\neast\nroad 8\ntable 10 1\n";
    let level = Level::read(text).expect("a level");
    let angles: Vec<u32> = (level.course.toys.iter())
        .filter_map(|t| match t {
            Toy::Flipper { rest, .. } => Some(rest.to_bits()),
            _ => None,
        })
        .collect();
    assert_eq!(angles, [3_208_167_025, 1_060_683_377]);
}
