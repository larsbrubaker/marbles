//! What going back and replaying costs on this device: the plan's netcode saves the simulation
//! every tick and, when a correction arrives, restores an old one and runs forward to now. This
//! times each part on a full game's worth of bodies (eight marbles and forty crates on Timber
//! Run), so the number comes from the phone in the player's hand and not from a guess.

use box3d_rust::body::create_body;
use box3d_rust::hull::make_box_hull;
use box3d_rust::shape::create_hull_shape;
use box3d_rust::types::{default_body_def, default_shape_def, BodyType};
use glam::{Vec2, Vec3};
use web_time::Instant;

use crate::physics::bv;
use crate::sim::{Command, Sim};

/// How many ticks a correction goes back: about 130 ms of network delay.
pub const REWIND: u32 = 8;

/// Milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub step: f64,
    pub save: f64,
    pub restore: f64,
    /// Restore, then `REWIND` ticks, each stepped and saved again: measured whole.
    pub rewind: f64,
    pub bytes: usize,
}

/// Runs for a second or less on a phone.
pub fn measure() -> Cost {
    let mut sim = Sim::with(8);
    for i in 0..40 {
        let mut d = default_body_def();
        d.type_ = BodyType::Dynamic;
        // On the finish deck, five by four by two.
        let (x, y, z) = (i % 5, (i / 5) % 4, i / 20);
        d.position = bv(Vec3::new(
            -8.4 + 0.9 * x as f32,
            -0.5 + 1.1 * y as f32,
            2.3 + 0.55 * z as f32,
        ));
        let body = create_body(&mut sim.world, &d);
        let hull = make_box_hull(0.25, 0.25, 0.25);
        create_hull_shape(&mut sim.world, body, &default_shape_def(), &hull.base);
    }
    let run = |sim: &mut Sim, tick: u32| {
        let commands: [Command; 8] = std::array::from_fn(|i| {
            let way = [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y][((tick / 30) as usize + i) % 4];
            Command::new(way * 0.3, false)
        });
        sim.step(&commands);
    };
    // Let everything land first.
    for tick in 0..60 {
        run(&mut sim, tick);
    }
    // A browser's clock may tick only once a millisecond, so each part is timed over many goes.
    let each = |goes: u32, from: Instant| from.elapsed().as_secs_f64() * 1000.0 / f64::from(goes);

    let from = Instant::now();
    for tick in 0..120 {
        run(&mut sim, tick);
    }
    let step = each(120, from);

    let from = Instant::now();
    let mut saved = sim.save();
    for _ in 1..60 {
        saved = sim.save();
    }
    let save = each(60, from);

    let from = Instant::now();
    for _ in 0..60 {
        assert!(sim.restore(&saved), "a save just made can be read");
    }
    let restore = each(60, from);

    let from = Instant::now();
    for _ in 0..12 {
        assert!(sim.restore(&saved), "a save just made can be read");
        for tick in 0..REWIND {
            run(&mut sim, tick);
            std::hint::black_box(sim.save());
        }
    }
    let rewind = each(12, from);
    Cost {
        step,
        save,
        restore,
        rewind,
        bytes: saved.bytes(),
    }
}
