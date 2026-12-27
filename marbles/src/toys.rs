//! A course's moving toys in the physics. Where each is depends on the tick alone, so it is the
//! same for every player and every replay; the bodies are pushed there each tick, so what they
//! meet is batted, not jumped into. `course` says what there is and `course_look` draws it.

use box3d_rust::body::{body_set_target_transform, create_body};
use box3d_rust::geometry::Capsule;
use box3d_rust::hull::make_offset_box_hull;
use box3d_rust::math_functions::compute_cos_sin;
use box3d_rust::shape::{create_capsule_shape, create_hull_shape};
use box3d_rust::types::{default_body_def, BodyType};
use box3d_rust::world::World;
use box3d_rust::{BodyId, Transform};
use glam::{Quat, Vec2, Vec2Swizzles, Vec3};

use crate::course::{self, Toy, MARBLE_R, TIP};
use crate::physics::{bq, bv, wood};
use crate::sim::{Pose, DT};
use crate::windup;

/// How thick a bar or a paddle is, and how high its middle is over the floor.
pub(crate) const BAR_R: f32 = 0.2;
const BAR_OVER: f32 = 0.34;
/// How thick a platform is, and the rails along its sides.
const SHUTTLE_THICK: f32 = 0.3;
const LIP: f32 = 0.05;
/// Ticks a paddle takes to bat, how long it stays there, and to come back.
const BAT: [u32; 3] = [7, 16, 30];

/// A turn about z.
pub(crate) fn yaw(angle: f32) -> Quat {
    let half = compute_cos_sin(angle / 2.0);
    Quat::from_xyzw(0.0, 0.0, half.sine, half.cosine).normalize()
}

/// 0 to 1, easing off at both ends.
pub(crate) fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far something that goes one way, waits, comes back and waits has got: a fifth of its beat
/// at each end.
fn to_and_fro(tick: u32, ticks: u32) -> f32 {
    let t = (tick % ticks) as f32 / ticks as f32;
    if t < 0.5 {
        ease((t - 0.2) / 0.3)
    } else {
        1.0 - ease((t - 0.7) / 0.3)
    }
}

impl Toy {
    /// Where it is at a tick, last set off at `set_off` if it is something that waits for that.
    pub fn pose(&self, tick: u32, set_off: Option<u32>) -> Pose {
        match *self {
            Toy::Hammer {
                axle,
                ticks,
                phase,
                side,
            } => {
                let t = ((tick + phase) % ticks) as f32 / ticks as f32;
                let swing = compute_cos_sin(t * std::f32::consts::TAU).sine * course::HAMMER_SWING;
                let half = compute_cos_sin(swing / 2.0);
                let turn = Quat::from_xyzw(0.0, half.sine, 0.0, half.cosine).normalize();
                // It hangs the same way about its axle whichever way that points.
                let turn = match side {
                    true => quarter() * turn,
                    false => turn,
                };
                Pose { at: axle, turn }
            }
            Toy::Sweeper { at, ticks, .. } => {
                let t = (tick % ticks) as f32 / ticks as f32;
                Pose {
                    at: at + Vec3::Z * BAR_OVER,
                    turn: yaw(t * std::f32::consts::TAU),
                }
            }
            Toy::Flipper {
                at,
                rest,
                swing,
                ticks,
                phase,
                ..
            } => {
                let now = (tick + phase) % ticks;
                let [up, held, back] = BAT;
                let out = if now < up {
                    now as f32 / up as f32
                } else if now < up + held {
                    1.0
                } else {
                    1.0 - ease((now - up - held) as f32 / back as f32)
                };
                Pose {
                    at: at + Vec3::Z * BAR_OVER,
                    turn: yaw(rest + swing * out),
                }
            }
            Toy::Shuttle { a, b, ticks, .. } => Pose {
                at: a.lerp(b, to_and_fro(tick, ticks)),
                turn: Quat::IDENTITY,
            },
            Toy::Seesaw { at, way, ticks, .. } => {
                // At an angle this small its sine is as good: an end that is down is within a
                // centimetre of the road.
                let half = compute_cos_sin(TIP * (to_and_fro(tick, ticks) - 0.5));
                let axis = Vec3::Z.cross(way.extend(0.0)) * half.sine;
                let turn = Quat::from_xyzw(axis.x, axis.y, axis.z, half.cosine).normalize();
                Pose { at, turn }
            }
            Toy::Crab {
                at,
                side,
                reach,
                ticks,
                phase,
            } => {
                let t = ((tick + phase) % ticks) as f32 / ticks as f32;
                windup::crab(at, side, reach, t)
            }
            Toy::Bird {
                at,
                from,
                ticks,
                phase,
            } => windup::bird(at, from, (tick + phase) % ticks),
            Toy::Glove { at, way, .. } => {
                windup::glove(at, way, set_off.map(|t| tick.saturating_sub(t)))
            }
            Toy::Roller {
                at,
                way,
                ticks,
                phase,
            } => {
                let t = ((tick + phase) % ticks) as f32 / ticks as f32;
                windup::roller(at, way, t)
            }
        }
    }

    /// How fast the floor it makes moves under a marble at `at`, if it stands on it.
    pub(crate) fn carries(&self, at: Vec3, tick: u32) -> Option<Vec2> {
        let Toy::Shuttle { half, .. } = *self else {
            return None;
        };
        let own = self.pose(tick, None).at;
        let off = at - own;
        let on = off.x.abs() < half.x && off.y.abs() < half.y;
        let near = (off.z - MARBLE_R).abs() < 0.15;
        (on && near).then(|| (own - self.pose(tick.max(1) - 1, None).at).truncate() / DT)
    }

    pub(crate) fn add(&self, world: &mut World) -> BodyId {
        let start = self.pose(0, None);
        let mut d = default_body_def();
        d.type_ = BodyType::Kinematic;
        d.position = bv(start.at);
        d.rotation = bq(start.turn);
        let body = create_body(world, &d);
        let mut def = wood();
        def.base_material.restitution = 0.4;
        let mut bar = |a: Vec3, b: Vec3, radius: f32| {
            let c = Capsule {
                center1: bv(a),
                center2: bv(b),
                radius,
            };
            create_capsule_shape(world, body, &def, &c);
        };
        match *self {
            Toy::Hammer { .. } => {
                let head = Vec3::NEG_Z * course::HAMMER_ARM;
                let half = Vec3::X * course::HAMMER_HALF;
                bar(head - half, head + half, course::HAMMER_R);
            }
            Toy::Sweeper { arm, .. } => {
                let end = Vec3::X * (arm - BAR_R);
                bar(-end, end, BAR_R);
            }
            Toy::Flipper { long, .. } => bar(Vec3::ZERO, Vec3::X * (long - BAR_R), BAR_R),
            Toy::Shuttle { .. } | Toy::Seesaw { .. } => {
                let (along, half) = match *self {
                    // Its breadth is across its way, whichever that is.
                    Toy::Seesaw { way, half, .. } if way.x == 0.0 => (way, half.yx()),
                    Toy::Seesaw { way, half, .. } => (way, half),
                    Toy::Shuttle { a, b, half, .. } => ((b - a).truncate(), half),
                    _ => return body,
                };
                let floor = Vec3::NEG_Z * (SHUTTLE_THICK / 2.0);
                let slab = make_offset_box_hull(half.x, half.y, SHUTTLE_THICK / 2.0, bv(floor));
                create_hull_shape(world, body, &wood(), &slab.base);
                // Lips along the way it goes, so only its ends are open.
                let along = along.abs();
                let flat = along.x > along.y;
                for side in [-1.0f32, 1.0] {
                    let (at, size) = match flat {
                        true => (
                            Vec2::new(0.0, side * (half.y - LIP)),
                            Vec2::new(half.x, LIP),
                        ),
                        false => (
                            Vec2::new(side * (half.x - LIP), 0.0),
                            Vec2::new(LIP, half.y),
                        ),
                    };
                    let high = course::RAIL_HIGH / 2.0;
                    let lip = make_offset_box_hull(size.x, size.y, high, bv(at.extend(high)));
                    create_hull_shape(world, body, &wood(), &lip.base);
                }
            }
            // The wind-up toys knock marbles away without one (`windup`).
            _ => {}
        }
        body
    }
}

/// A quarter turn about z, so what stood toward y stands toward x.
fn quarter() -> Quat {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    Quat::from_xyzw(0.0, 0.0, -half, half)
}

/// Sends a toy to `to`, over one tick.
pub(crate) fn drive(world: &mut World, body: BodyId, to: Pose) {
    let target = Transform {
        p: bv(to.at),
        q: bq(to.turn),
    };
    body_set_target_transform(world, body, target, DT, true);
}
