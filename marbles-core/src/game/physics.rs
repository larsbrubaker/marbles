//! Rapier3d world for one marble rolling on a static plane.
//!
//! The plane is a thin static cuboid centered at the origin, sized to the
//! current playfield in world units. The ball is a dynamic rigid body with a
//! sphere collider sitting on top of the plane.
//!
//! Gravity, tilt scale, damping, friction, restitution, and max-speed are
//! held in [`PhysicsTuning`] on the model so the in-app tuning window can
//! dial them in live.

use nalgebra::{vector, Vector3};
use rapier3d::prelude::*;

use crate::game::tilt::TiltState;

/// Marble radius in meters.
pub const BALL_RADIUS: f32 = 0.15;

/// Plane thickness — only used by the static collider, never visible.
const PLANE_THICKNESS: f32 = 0.10;

/// Live-tunable physics parameters. Stored on `GameModel` and read each
/// fixed step. Defaults are a first-pass guess to slow the ball down from
/// the previous "way too fast" feel — the tuning window dials them in.
#[derive(Debug, Clone, Copy)]
pub struct PhysicsTuning {
    /// Newtons of horizontal force per m/s² of accelerometer reading.
    pub tilt_force_scale: f32,
    /// Radius around neutral tilt ignored by controls, in horizontal m/s².
    pub control_dead_zone_radius: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub ground_friction: f32,
    pub ball_friction: f32,
    pub ground_restitution: f32,
    pub ball_restitution: f32,
    /// Hard cap on ball linear speed (m/s). Velocity is clamped after each step.
    pub max_speed_m_s: f32,
    /// Magnitude of `-Y` gravity (m/s²). Positive number.
    pub gravity_m_s2: f32,
}

impl Default for PhysicsTuning {
    fn default() -> Self {
        Self {
            tilt_force_scale: 0.3,
            control_dead_zone_radius: 0.25,
            linear_damping: 1.5,
            angular_damping: 2.0,
            ground_friction: 0.7,
            ball_friction: 0.7,
            ground_restitution: 0.1,
            ball_restitution: 0.2,
            max_speed_m_s: 3.0,
            gravity_m_s2: 9.8,
        }
    }
}

pub struct PhysicsWorld {
    pub gravity: Vector3<f32>,
    pub integration_parameters: IntegrationParameters,
    pub physics_pipeline: PhysicsPipeline,
    pub island_manager: IslandManager,
    pub broad_phase: DefaultBroadPhase,
    pub narrow_phase: NarrowPhase,
    pub bodies: RigidBodySet,
    pub colliders: ColliderSet,
    pub impulse_joints: ImpulseJointSet,
    pub multibody_joints: MultibodyJointSet,
    pub ccd_solver: CCDSolver,
    pub query_pipeline: QueryPipeline,
    pub ball: RigidBodyHandle,
    pub ball_collider: ColliderHandle,
    pub ground: ColliderHandle,
    pub plane_half_x: f32,
    pub plane_half_z: f32,
}

impl PhysicsWorld {
    pub fn new(playfield_w: f32, playfield_h: f32) -> Self {
        let tuning = PhysicsTuning::default();
        let mut bodies = RigidBodySet::new();
        let mut colliders = ColliderSet::new();

        let half_x = playfield_w * 0.5;
        let half_z = playfield_h * 0.5;

        // Static plane: a thin cuboid centered at y = -thickness/2 so the
        // ball at y = BALL_RADIUS rests with its bottom flush at y = 0.
        let ground = ColliderBuilder::cuboid(half_x, PLANE_THICKNESS * 0.5, half_z)
            .translation(vector![0.0, -PLANE_THICKNESS * 0.5, 0.0])
            .friction(tuning.ground_friction)
            .restitution(tuning.ground_restitution)
            .build();
        let ground_handle = colliders.insert(ground);

        // Dynamic ball.
        let ball_body = RigidBodyBuilder::dynamic()
            .translation(vector![0.0, BALL_RADIUS + 0.01, 0.0])
            .linear_damping(tuning.linear_damping)
            .angular_damping(tuning.angular_damping)
            .ccd_enabled(true)
            .build();
        let ball_handle = bodies.insert(ball_body);
        let ball_collider = ColliderBuilder::ball(BALL_RADIUS)
            .density(1.0)
            .friction(tuning.ball_friction)
            .restitution(tuning.ball_restitution)
            .build();
        let ball_collider_handle =
            colliders.insert_with_parent(ball_collider, ball_handle, &mut bodies);

        Self {
            gravity: vector![0.0, -tuning.gravity_m_s2, 0.0],
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            bodies,
            colliders,
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline: QueryPipeline::new(),
            ball: ball_handle,
            ball_collider: ball_collider_handle,
            ground: ground_handle,
            plane_half_x: half_x,
            plane_half_z: half_z,
        }
    }

    /// Resize the playfield. Replaces the ground collider's shape; the ball
    /// is not repositioned (so resizing mid-roll keeps physics continuous,
    /// though the ball may end up off the new plane — handled by clamping
    /// below).
    pub fn resize_playfield(&mut self, playfield_w: f32, playfield_h: f32) {
        self.plane_half_x = playfield_w * 0.5;
        self.plane_half_z = playfield_h * 0.5;
        if let Some(collider) = self.colliders.get_mut(self.ground) {
            collider.set_shape(SharedShape::cuboid(
                self.plane_half_x,
                PLANE_THICKNESS * 0.5,
                self.plane_half_z,
            ));
        }
    }

    /// Run one fixed-timestep update. `dt` is forwarded to rapier as the
    /// integration step; the scheduler ensures it stays at `1/60`. The
    /// tuning struct is read fresh each step so live edits from the
    /// tuning window take effect immediately.
    pub fn tick(&mut self, dt: f32, tilt: &TiltState, tuning: &PhysicsTuning) {
        self.integration_parameters.dt = dt;
        self.gravity.y = -tuning.gravity_m_s2;

        // Apply live tuning to ground collider (friction/restitution) — cheap.
        if let Some(g) = self.colliders.get_mut(self.ground) {
            g.set_friction(tuning.ground_friction);
            g.set_restitution(tuning.ground_restitution);
        }
        if let Some(bc) = self.colliders.get_mut(self.ball_collider) {
            bc.set_friction(tuning.ball_friction);
            bc.set_restitution(tuning.ball_restitution);
        }

        // Apply tilt as a horizontal force on the ball before stepping,
        // plus live damping.
        if let Some(body) = self.bodies.get_mut(self.ball) {
            body.set_linear_damping(tuning.linear_damping);
            body.set_angular_damping(tuning.angular_damping);
            let (force_x, force_z) =
                apply_radial_dead_zone(tilt.force_x, tilt.force_z, tuning.control_dead_zone_radius);
            let f = vector![
                force_x * tuning.tilt_force_scale,
                0.0,
                force_z * tuning.tilt_force_scale,
            ];
            body.reset_forces(true);
            body.add_force(f, true);
        }

        let physics_hooks = ();
        let event_handler = ();
        self.physics_pipeline.step(
            &self.gravity,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.ccd_solver,
            Some(&mut self.query_pipeline),
            &physics_hooks,
            &event_handler,
        );

        // Clamp horizontal speed to the tuning cap (Y kept intact so
        // gravity/jump arcs still resolve naturally). Doing this after
        // the step prevents runaway acceleration from a sustained tilt.
        if let Some(body) = self.bodies.get_mut(self.ball) {
            let v = *body.linvel();
            let horiz_sq = v.x * v.x + v.z * v.z;
            let cap = tuning.max_speed_m_s;
            if horiz_sq > cap * cap && cap > 0.0 {
                let scale = cap / horiz_sq.sqrt();
                body.set_linvel(vector![v.x * scale, v.y, v.z * scale], true);
            }
        }

        // Keep the ball on the playfield. Until we add visible wall colliders,
        // clamp the center to the legal range and kill only the velocity
        // component pushing farther out.
        if let Some(body) = self.bodies.get_mut(self.ball) {
            if body.translation().y < -2.0 {
                body.set_translation(vector![0.0, BALL_RADIUS + 0.01, 0.0], true);
                body.set_linvel(vector![0.0, 0.0, 0.0], true);
                body.set_angvel(vector![0.0, 0.0, 0.0], true);
            } else {
                clamp_ball_to_playfield(body, self.plane_half_x, self.plane_half_z);
            }
        }
    }

    /// World-space position of the ball center. (x, y, z) in meters.
    pub fn ball_position(&self) -> Vector3<f32> {
        self.bodies
            .get(self.ball)
            .map(|b| *b.translation())
            .unwrap_or_else(|| vector![0.0, BALL_RADIUS, 0.0])
    }
}

fn apply_radial_dead_zone(x: f32, z: f32, radius: f32) -> (f32, f32) {
    let radius = radius.max(0.0);
    let mag_sq = x * x + z * z;
    if mag_sq <= radius * radius {
        return (0.0, 0.0);
    }
    let mag = mag_sq.sqrt();
    let scale = (mag - radius) / mag;
    (x * scale, z * scale)
}

fn clamp_ball_to_playfield(body: &mut RigidBody, plane_half_x: f32, plane_half_z: f32) {
    let max_x = (plane_half_x - BALL_RADIUS).max(0.0);
    let max_z = (plane_half_z - BALL_RADIUS).max(0.0);
    let mut pos = *body.translation();
    let mut vel = *body.linvel();
    let mut hit_edge = false;

    if pos.x < -max_x {
        pos.x = -max_x;
        if vel.x < 0.0 {
            vel.x = 0.0;
        }
        hit_edge = true;
    } else if pos.x > max_x {
        pos.x = max_x;
        if vel.x > 0.0 {
            vel.x = 0.0;
        }
        hit_edge = true;
    }

    if pos.z < -max_z {
        pos.z = -max_z;
        if vel.z < 0.0 {
            vel.z = 0.0;
        }
        hit_edge = true;
    } else if pos.z > max_z {
        pos.z = max_z;
        if vel.z > 0.0 {
            vel.z = 0.0;
        }
        hit_edge = true;
    }

    if hit_edge {
        body.set_translation(pos, true);
        body.set_linvel(vel, true);
    }
}

#[cfg(test)]
mod tests {
    use super::apply_radial_dead_zone;

    #[test]
    fn radial_dead_zone_zeros_inside_radius() {
        assert_eq!(apply_radial_dead_zone(0.1, 0.1, 0.25), (0.0, 0.0));
    }

    #[test]
    fn radial_dead_zone_subtracts_radius_outside() {
        let (x, z) = apply_radial_dead_zone(3.0, 4.0, 2.0);
        assert!((x - 1.8).abs() < 0.0001);
        assert!((z - 2.4).abs() < 0.0001);
    }
}
