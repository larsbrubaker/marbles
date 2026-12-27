//! The wind-up toys: a crab that scuttles over a deck and nips, a bird that pecks a spot on the
//! road, a boxing glove that punches a moment after its plate is rolled over, and a roller that
//! goes round and round. How each moves is a fixed beat; only the glove waits to be set off, so
//! when it was is part of the simulation. `windup_look` draws them.

use box3d_rust::body::body_set_linear_velocity;
use box3d_rust::hull::make_box_hull;
use box3d_rust::math_functions::{atan2, compute_cos_sin};
use box3d_rust::shape::create_hull_shape;
use box3d_rust::world::World;
use glam::{Quat, Vec2, Vec3};

use crate::course::{Toy, MARBLE_R};
use crate::physics::{bv, wood};
use crate::sim::{Pose, Sim};
use crate::state::Event;
use crate::toys::{ease, yaw};

/// The way from the bird's hip to the tip of its beak with its head down.
pub(crate) const BEAK: Vec3 = Vec3::new(1.6, 0.0, -0.95);
/// How far it lifts its head, radians.
const LIFT: f32 = 0.72;
/// Ticks its head takes to come down, how long it stays, and to go up again; and how long after
/// one peck the next begins. It pecks twice, then looks about.
const PECK: [u32; 3] = [8, 3, 11];
const AGAIN: u32 = 28;
/// How fast it knocks a marble away, m/s.
const KNOCK: f32 = 3.0;
/// How fast the glove does: as fast as it goes.
const PUNCHED: f32 = 5.4;

/// The glove's box: how deep, wide and high, and how far the glove's middle is before its face at
/// rest.
pub(crate) const BOX: Vec3 = Vec3::new(0.7, 0.9, 0.95);
pub(crate) const GLOVE_R: f32 = 0.34;
const GLOVE_AT: f32 = 0.26;
const PUNCH: f32 = 1.55;
/// Ticks from the plate to the punch, for it to go out, to stay there, and to come back.
const THROW: [u32; 4] = [14, 17, 12, 34];
/// The plate, half its size: along the road and over it.
pub(crate) const PLATE: Vec2 = Vec2::new(0.4, 0.9);

/// The roller's rounds: half of each straight, and how wide its turns are.
const STRAIGHT: f32 = 1.2;
const TURN: f32 = 1.25;
/// Its drum: how far before its middle, how thick, and half how wide.
pub(crate) const DRUM: Vec3 = Vec3::new(0.5, 0.4, 0.5);

/// The crab's body: half how wide between its ends, and how thick.
const CRAB: Vec2 = Vec2::new(0.45, 0.34);
/// How far it lunges when it nips.
const NIP: f32 = 0.24;

/// A turn about z that takes x to `way`.
fn facing(way: Vec2) -> Quat {
    yaw(atan2(way.y, way.x))
}

/// How far out something is that goes out as fast as it can, stays and comes back, `t` ticks after it begins.
fn out_and_back(t: u32, [out, stay, back]: [u32; 3]) -> f32 {
    if t < out {
        t as f32 / out as f32
    } else if t < out + stay {
        1.0
    } else {
        1.0 - ease((t - out - stay) as f32 / back as f32)
    }
}

/// Side to side, stopping at each end to nip twice.
pub(crate) fn crab(at: Vec3, side: Vec2, reach: f32, t: f32) -> Pose {
    let across = if t < 0.5 {
        ease(t / 0.32)
    } else {
        1.0 - ease((t - 0.5) / 0.32)
    };
    // The last third of each half is for nipping.
    let rest = ((t * 2.0).fract() - 0.68) / 0.32;
    let nip = if rest > 0.0 {
        let half = (rest * 2.0).fract();
        ease(half * 3.0) - ease((half - 0.4) * 2.5)
    } else {
        0.0
    };
    // It faces the player, whichever way the road goes.
    let front = -side.perp().abs();
    let flat = side * reach * (across * 2.0 - 1.0) + front * NIP * nip;
    Pose {
        at: at + flat.extend(0.0),
        turn: facing(front),
    }
}

/// Where the bird's hip is.
pub(crate) fn hip(at: Vec3, from: Vec2) -> Vec3 {
    at + (from * BEAK.x).extend(-BEAK.z)
}

pub(crate) fn bird(at: Vec3, from: Vec2, now: u32) -> Pose {
    let t = if now < AGAIN { now } else { now - AGAIN };
    let down = out_and_back(t, PECK);
    let half = compute_cos_sin(-LIFT * (1.0 - down) / 2.0);
    let nod = Quat::from_xyzw(0.0, half.sine, 0.0, half.cosine).normalize();
    Pose {
        at: hip(at, from),
        turn: facing(-from) * nod,
    }
}

/// Where the glove's box has the middle of its face, `at` being its back on the road's edge.
pub(crate) fn face(at: Vec3, way: Vec2) -> Vec3 {
    at + (way * BOX.x).extend(MARBLE_R + 0.04)
}

/// `since`: ticks since it was set off.
pub(crate) fn glove(at: Vec3, way: Vec2, since: Option<u32>) -> Pose {
    let [wait, out, stay, back] = THROW;
    let far = match since {
        Some(t) if t >= wait => out_and_back(t - wait, [out, stay, back]),
        _ => 0.0,
    };
    Pose {
        at: face(at, way) + (way * (GLOVE_AT + PUNCH * far)).extend(0.0),
        turn: facing(way),
    }
}

/// Round a long ring at an even speed, `t` of the way.
pub(crate) fn roller(at: Vec3, way: Vec2, t: f32) -> Pose {
    let bend = std::f32::consts::PI * TURN;
    let half = 2.0 * STRAIGHT + bend;
    // The second half is the first, turned round.
    let gone = t * 2.0 * half;
    let (gone, sign) = if gone < half {
        (gone, 1.0)
    } else {
        (gone - half, -1.0)
    };
    let left = way.perp();
    let (spot, angle) = if gone < 2.0 * STRAIGHT {
        (way * (gone - STRAIGHT) - left * TURN, 0.0)
    } else {
        let angle = (gone - 2.0 * STRAIGHT) / TURN;
        let c = compute_cos_sin(angle);
        let out = way * c.sine - left * c.cosine;
        (way * STRAIGHT + out * TURN, angle)
    };
    Pose {
        at: at + (spot * sign).extend(0.0),
        turn: facing(way * sign) * yaw(angle),
    }
}

/// Round where something is hit: from one point to the other, how thick, and how fast it knocks a
/// marble away, m/s.
struct Fist {
    a: Vec3,
    b: Vec3,
    r: f32,
    knock: f32,
}

impl Toy {
    /// What of it, stood at `pose`, knocks marbles away. These are not bodies in the physics: one
    /// that moves whatever is before it would press a marble through a road or over a rail, and
    /// this only ever sends it off along the ground.
    fn fists(&self, pose: Pose) -> Vec<Fist> {
        let fist = |a: Vec3, b: Vec3, r: f32, knock: f32| Fist {
            a: pose.at + pose.turn * a,
            b: pose.at + pose.turn * b,
            r,
            knock,
        };
        match self {
            Toy::Crab { .. } => {
                let end = Vec3::Y * CRAB.x;
                let up = Vec3::Z * CRAB.y;
                vec![fist(up - end, up + end, CRAB.y, KNOCK)]
            }
            Toy::Bird { .. } => vec![fist(BEAK, BEAK, 0.06, KNOCK)],
            Toy::Glove { .. } => {
                vec![fist(Vec3::NEG_X * 0.1, Vec3::ZERO, GLOVE_R, PUNCHED)]
            }
            Toy::Roller { .. } => {
                let drum = Vec3::new(DRUM.x, 0.0, DRUM.y);
                let end = Vec3::Y * (DRUM.z - 0.1);
                let axle = |x: f32| Vec3::new(x, 0.0, DRUM.y);
                vec![
                    fist(drum - end, drum + end, DRUM.y, KNOCK),
                    fist(axle(-0.35), axle(0.3), 0.45, KNOCK),
                ]
            }
            _ => Vec::new(),
        }
    }

    /// Adds what of it stands still to the ground.
    pub(crate) fn add_still(&self, world: &mut World) {
        if let Toy::Glove { at, way, .. } = *self {
            let mut d = box3d_rust::types::default_body_def();
            d.position = bv(at + (way * BOX.x / 2.0).extend(BOX.z / 2.0));
            d.rotation = crate::physics::bq(facing(way));
            let body = box3d_rust::body::create_body(world, &d);
            let hull = make_box_hull(BOX.x / 2.0, BOX.y / 2.0, BOX.z / 2.0);
            create_hull_shape(world, body, &wood(), &hull.base);
        }
    }
}

impl Sim {
    /// Sets off each glove whose plate a marble is on, unless it is still at the last one.
    pub(crate) fn trip(&mut self) {
        let Some(course) = self.course else {
            return;
        };
        for (i, toy) in course.toys.iter().enumerate() {
            let Toy::Glove { way, plate, .. } = *toy else {
                continue;
            };
            let busy = |t: u32| self.tick - t < THROW.iter().sum();
            if self.set_off[i].is_some_and(busy) {
                continue;
            }
            let on = (0..self.marbles.len()).any(|who| {
                let off = self.marble(who).at - plate;
                let (over, along) = (off.truncate().dot(way), off.truncate().dot(way.perp()));
                along.abs() < PLATE.x && over.abs() < PLATE.y && (off.z - MARBLE_R).abs() < 0.25
            });
            if on {
                self.set_off[i] = Some(self.tick);
            }
        }
    }

    /// Knocks away whoever a wind-up toy has run into.
    pub(crate) fn wallop(&mut self) {
        let Some(course) = self.course else {
            return;
        };
        for (toy, set_off) in course.toys.iter().zip(self.set_off.clone()) {
            self.walloped(toy, self.tick, set_off);
        }
    }

    /// Knocks away whoever this one has run into at its own `tick`, and says who that was.
    pub(crate) fn walloped(&mut self, toy: &Toy, tick: u32, set_off: Option<u32>) -> Vec<usize> {
        let pose = toy.pose(tick, set_off);
        let mut who_was = Vec::new();
        for fist in toy.fists(pose) {
            for who in 0..self.marbles.len() {
                if self.hit(who, &fist, pose.turn * Vec3::X) {
                    who_was.push(who);
                }
            }
        }
        who_was
    }

    /// `front`: the way what hits it faces, for one that is right in its middle.
    fn hit(&mut self, who: usize, fist: &Fist, front: Vec3) -> bool {
        if self.marbles[who].state.gone() {
            return false;
        }
        let at = self.marble(who).at;
        let along = fist.b - fist.a;
        let t = (at - fist.a).dot(along) / along.length_squared().max(1e-6);
        let off = at - (fist.a + along * t.clamp(0.0, 1.0));
        if off.length() > MARBLE_R + fist.r {
            return false;
        }
        let flat = off.truncate();
        let away = if flat.length() > 0.05 {
            flat.normalize()
        } else {
            front.truncate().normalize_or(Vec2::X)
        };
        let v = self.velocity(who);
        let short = fist.knock - v.truncate().dot(away);
        if short > 0.0 {
            let v = v + (away * short).extend(0.0);
            body_set_linear_velocity(&mut self.world, self.marbles[who].body, bv(v));
        }
        if short > fist.knock / 2.0 {
            let on = at - (away * MARBLE_R).extend(MARBLE_R);
            self.events.push((who, Event::Bumped(on)));
        }
        short > 0.0
    }

    pub(crate) fn hash_windups(&self, mut hash: u64) -> u64 {
        for (i, t) in self.set_off.iter().enumerate() {
            if let Some(t) = t {
                hash = (hash ^ (i as u64) << 32 ^ u64::from(*t)).wrapping_mul(0x0100_0000_01B3);
            }
        }
        hash
    }
}
