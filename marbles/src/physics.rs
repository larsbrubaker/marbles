//! The plumbing between the game and box3d: its numbers and glam's, the world a game is played in,
//! and the pieces every place and marble is made of. `sim`, `roads`, `toys` and `floor` use it.

use box3d_rust::body::create_body;
use box3d_rust::geometry::{Capsule, Sphere};
use box3d_rust::shape::{create_capsule_shape, create_sphere_shape};
use box3d_rust::types::{
    default_body_def, default_shape_def, default_world_def, BodyType, ShapeDef,
};
use box3d_rust::world::World;
use box3d_rust::{BodyId, Quat as BQuat, ShapeId, Vec3 as BVec3};
use glam::{Mat3, Quat, Vec3};

use crate::course::{self, MARBLE_R};

/// m/s²: heavier than Earth, so a drop at this size reads as quick, not floaty.
pub(crate) const GRAVITY: f32 = 14.0;
pub(crate) const MARBLE_KG: f32 = 1.0;
pub(crate) const COURSE: u64 = 0x1;
/// The marble's shape category; everything else is the course.
pub(crate) const MARBLE: u64 = 0x2;
/// Walls that stop only the big ball of a hill (`climb`) and what rolls down at it.
pub(crate) const BIG_ONLY: u64 = 0x4;

pub(crate) fn bv(p: Vec3) -> BVec3 {
    BVec3 {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

pub(crate) fn gv(p: BVec3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

pub(crate) fn bq(r: Quat) -> BQuat {
    BQuat {
        v: bv(Vec3::new(r.x, r.y, r.z)),
        s: r.w,
    }
}

pub(crate) fn gq(r: BQuat) -> Quat {
    Quat::from_xyzw(r.v.x, r.v.y, r.v.z, r.s)
}

/// The turn that takes x along `along` and keeps y level, from square roots alone.
pub(crate) fn frame(along: Vec3) -> Quat {
    let x = along.normalize();
    let y = Vec3::Z.cross(x).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}

pub(crate) fn wood() -> ShapeDef {
    let mut d = default_shape_def();
    d.base_material.friction = 0.9;
    d.base_material.restitution = 0.1;
    d.filter.category_bits = COURSE;
    d
}

/// A post for marbles to bounce off, its round top clear of any marble so one only meets its side.
pub(crate) fn add_post(world: &mut World, body: BodyId, foot: Vec3, bounce: f32) -> ShapeId {
    let c = Capsule {
        center1: bv(foot - Vec3::Z * 0.1),
        center2: bv(foot + Vec3::Z * course::PEG_HIGH),
        radius: course::PEG_R,
    };
    let mut def = wood();
    def.base_material.friction = 0.2;
    def.base_material.restitution = bounce;
    create_capsule_shape(world, body, &def, &c)
}

pub(crate) fn empty_world() -> World {
    let mut def = default_world_def();
    def.gravity = bv(Vec3::new(0.0, 0.0, -GRAVITY));
    // The marble never rests for long, and a sleeping body would answer a push a tick late.
    def.enable_sleep = false;
    World::new(&def)
}

/// A marble at `at`, at rest.
pub(crate) fn add_marble(world: &mut World, at: Vec3) -> (BodyId, ShapeId) {
    let mut d = default_body_def();
    d.type_ = BodyType::Dynamic;
    d.position = bv(at);
    d.is_bullet = true;
    d.allow_fast_rotation = true;
    let body = create_body(world, &d);
    let ball = Sphere {
        center: bv(Vec3::ZERO),
        radius: MARBLE_R,
    };
    let mut def = default_shape_def();
    def.density = MARBLE_KG / (4.0 / 3.0 * std::f32::consts::PI * MARBLE_R.powi(3));
    def.base_material.friction = 0.9;
    def.base_material.restitution = 0.1;
    def.filter.category_bits = MARBLE;
    def.filter.mask_bits = COURSE | MARBLE;
    def.enable_hit_events = true;
    (body, create_sphere_shape(world, body, &def, &ball))
}
