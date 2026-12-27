//! The wind-up toys on a road: they get in the way, and that is all they do.

use glam::{Vec2, Vec3};
use marbles::course::{Course, Toy, MARBLE_R};
use marbles::level::Level;
use marbles::sim::{Command, Sim, HZ};

const EACH: [&str; 4] = ["crab", "bird 7 0.5", "glove 8 0.5", "roller"];

fn course(pieces: &str) -> &'static Course {
    let text = format!("name Test\nworld tin\nroad 4 0.2\n{pieces}\n");
    let level = Level::read(&text).expect("a level");
    &Box::leak(Box::new(level)).course
}

/// A number from the last: the tests' own chance.
fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed >> 8
}

#[test]
fn nobody_is_pushed_off_or_into_anything() {
    for (n, piece) in EACH.iter().enumerate() {
        for way in ["", "east\n", "west\n"] {
            let course = course(&format!("{way}{piece}"));
            let mut sim = Sim::along(course, 8);
            let mut seed = n as u32 + 5;
            let mut hands = [Command::default(); 8];
            // What it hits on, not the bird's own perch over the rail.
            let on = |tick: u32| match course.toys[0] {
                Toy::Bird { at, .. } => at,
                Toy::Glove { plate, .. } => plate,
                toy => toy.pose(tick, None).at,
            };
            for _ in 0..HZ * 90 {
                let middle = on(sim.state(0).tick);
                for (who, hand) in hands.iter_mut().enumerate() {
                    if next(&mut seed).is_multiple_of(20) {
                        // They make for the toy, and past it, and about.
                        let part = |s: &mut u32| (next(s) % 201) as f32 / 100.0 - 1.0;
                        let to = (middle - sim.marble(who).at).truncate().normalize_or_zero();
                        let push = to * 0.8 + Vec2::new(part(&mut seed), part(&mut seed));
                        *hand = Command::new(push, next(&mut seed).is_multiple_of(4));
                    }
                }
                sim.step(&hands);
                for who in 0..8 {
                    let at = sim.marble(who).at;
                    let on = course
                        .under(at)
                        .map_or(f32::MIN, |r| r.nearest(at.truncate()).z);
                    assert_eq!(sim.state(who).falls, 0, "{way}{piece}: {who} fell at {at}");
                    assert!(
                        at.z - on > MARBLE_R * 0.7,
                        "{way}{piece}: {who} is in it at {at}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_glove_punches_whoever_rolls_over_its_plate_and_no_one_else() {
    let course = course("glove 9 0.3");
    let Toy::Glove { at, way, plate } = course.toys[0] else {
        panic!("no glove");
    };
    let most = |side: f32| {
        let mut sim = Sim::along(course, 1);
        // Down the road, over the plate or past the end of it.
        let from = plate + (way * side).extend(MARBLE_R) + Vec3::Y * 1.2;
        sim.place(0, from, Vec3::NEG_Y * 2.8);
        let (mut out, mut knocked) = (0.0f32, 0.0f32);
        for _ in 0..HZ {
            sim.step(&[Command::new(Vec2::NEG_Y * 0.35, false)]);
            out = out.max((sim.toys()[0].at - at).truncate().dot(way));
            knocked = knocked.max(sim.velocity(0).truncate().dot(way));
        }
        (out, knocked)
    };
    let (rest, still) = most(1.35);
    let (punch, knocked) = most(0.0);
    assert!(still < 0.5, "nothing touched it, yet it went at {still}");
    assert!(punch > rest + 0.7, "{punch} from {rest}");
    assert!(knocked > 2.0, "{knocked}");
}

#[test]
fn a_beak_knocks_away_whoever_is_under_it() {
    let course = course("bird 8 0.3");
    let Toy::Bird { at, .. } = course.toys[0] else {
        panic!("no bird");
    };
    let mut sim = Sim::along(course, 1);
    sim.place(0, at + Vec3::Z * MARBLE_R, Vec3::ZERO);
    let mut fast = 0.0f32;
    for _ in 0..HZ * 3 {
        sim.step(&[Command::default()]);
        fast = fast.max(sim.velocity(0).truncate().length());
    }
    assert!(fast > 2.0, "{fast}");
}

#[test]
fn being_set_off_winds_back_too() {
    let course = course("glove 8 0.3\nbird 7 0.3\ncrab\nroller");
    let mut sim = Sim::along(course, 2);
    let go = [Command::new(Vec2::NEG_Y * 0.6, false); 2];
    let Toy::Glove { at, way, .. } = course.toys[0] else {
        panic!("no glove");
    };
    let out = |sim: &Sim| (sim.toys()[0].at - at).truncate().dot(way);
    let rest = out(&sim);
    // Stopped between the plate and the punch.
    while out(&sim) < rest + 0.1 {
        sim.step(&go);
        assert!(sim.state(0).tick < HZ * 20, "it never went");
    }
    let saved = sim.save();
    let mut hashes = Vec::new();
    for _ in 0..HZ * 8 {
        sim.step(&go);
        hashes.push(sim.hash());
    }
    assert!(sim.restore(&saved));
    for hash in hashes {
        sim.step(&go);
        assert_eq!(sim.hash(), hash);
    }
}
