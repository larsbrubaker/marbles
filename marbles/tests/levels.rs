//! Every level can be rolled to its finish by a marble that only follows the middle of the way.

mod bot;

use marbles::levels;
use marbles::sim::HZ;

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
