//! Marbles on Timber Run or in the Knockout arena, moved in numbered ticks of a sixtieth of a second. A tick's only
//! input is one `Command` of whole numbers for each marble, and nothing here reads a clock, a random number or the
//! platform's trigonometry, so the same commands give the same run, bit for bit, on every
//! machine; `Sim::hash` is how a test (and later a server) checks that. `Sim::save` and
//! `Sim::restore` go back to an earlier tick, which is what a networked game will do when a
//! correction arrives.
//!
//! How the marble moves. Steering is a force through its middle; the road's friction makes it
//! roll, so it answers like a heavy ball rather than a cursor. A gentle drag gives it a top
//! speed. Holding the button brakes and winds up; letting go bursts it the way the player is
//! steering (or the way it is rolling). In the air steering is weak and the button does nothing.

use box3d_rust::body::{
    body_apply_force_to_center, body_disable, body_get_angular_velocity, body_get_contact_data,
    body_get_linear_velocity, body_get_transform, body_set_angular_velocity,
    body_set_linear_velocity, body_set_target_transform, body_set_transform, create_body,
};
use box3d_rust::geometry::{Capsule, Sphere};
use box3d_rust::hull::make_box_hull;
use box3d_rust::math_functions::compute_cos_sin;
use box3d_rust::mesh::create_mesh;
use box3d_rust::recording::hash_world_state;
use box3d_rust::recording::snapshot::{deserialize_into_shell, serialize_world};
use box3d_rust::recording::{GeometryRegistry, RecBuffer};
use box3d_rust::shape::{
    create_capsule_shape, create_hull_shape, create_mesh_shape, create_sphere_shape, shape_get_body,
};
use box3d_rust::types::{
    default_body_def, default_query_filter, default_shape_def, default_world_def, BodyType,
    ShapeDef,
};
use box3d_rust::world::{world_cast_ray_closest, world_get_contact_events, World};
use box3d_rust::{BodyId, Quat as BQuat, ShapeId, Transform, Vec3 as BVec3};
use glam::{Mat3, Quat, Vec2, Vec3};

use crate::arena::{self, Tile};
use crate::course::{self, MARBLE_R};
use crate::floor::Floor;
use crate::gremlin::{Gremlin, Trick, GRIP};
use crate::roads;

/// Ticks a second.
pub const HZ: u32 = 60;
pub const DT: f32 = 1.0 / HZ as f32;
const SUBSTEPS: i32 = 4;

/// m/s²: heavier than Earth, so a drop at this size reads as quick, not floaty.
const GRAVITY: f32 = 14.0;
/// A full push speeds a rolling marble up by this, m/s².
const PUSH: f32 = 9.0;
/// The share of that in the air.
const AIR_PUSH: f32 = 0.3;
/// Drag on the ground, per second: with `PUSH`, a top speed of 7.5 m/s on the flat.
const DRAG: f32 = 1.2;
/// The brake, m/s².
const BRAKE: f32 = 13.0;
/// Ticks of holding for a full burst, and the least that bursts at all.
pub const WIND_UP: u32 = 40;
const WIND_LEAST: u32 = 8;
/// A burst's added speed, m/s: at the least hold and at a full one.
const BURST: (f32, f32) = (1.5, 6.0);
/// Rolling, a solid ball's force moves 7/5 of its mass.
const ROLLING: f32 = 1.4;
const MARBLE_KG: f32 = 1.0;
/// Ticks from falling to being put back.
const BACK_AFTER: u32 = 40;

/// In the arena marbles throw each other harder than glass would: this much of the speed they met
/// at is added to each, and this much more to whoever is hit by a burst.
const SHOVE: f32 = 0.55;
const BURST_SHOVE: f32 = 0.6;
/// Ticks a burst counts for, and that a touch counts as the reason for a fall.
const BURSTING: u32 = 30;
const BLAMED: u32 = 180;

/// The marble's shape category; everything else is the course.
const MARBLE: u64 = 0x2;
const COURSE: u64 = 0x1;

/// What a player's hands say in one tick: three bytes, so a run is small to record and to send.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Command {
    /// The push along the world's x and y, -127 to 127; together no longer than 127.
    pub push: [i8; 2],
    pub button: bool,
}

impl Command {
    /// A push in the world's axes, of length up to 1.
    pub fn new(push: Vec2, button: bool) -> Command {
        let v = if push.is_finite() {
            push.clamp_length_max(1.0) * 127.0
        } else {
            Vec2::ZERO
        };
        Command {
            push: [v.x as i8, v.y as i8],
            button,
        }
    }

    pub(crate) fn vector(self) -> Vec2 {
        Vec2::new(f32::from(self.push[0]), f32::from(self.push[1])) / 127.0
    }
}

/// Something worth a sound or a word on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The marble hit something at this speed, m/s.
    Knock(f32),
    /// A burst, 0 to 1 of a full one.
    Burst(f32),
    Fell,
    /// Put back at a checkpoint.
    Back,
    Checkpoint(usize),
    Finish,
    /// It met another marble in an arena: where, and at what speed.
    Met(Vec3, f32),
    /// Out of the round, and who knocked it off, if anyone had touched it lately.
    Out(Option<usize>),
    /// A player who is out played this trick, here.
    Trick(Trick, Vec3),
}

/// What the game knows beyond the physics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// Ticks run.
    pub tick: u32,
    /// The tick of the first push, from which the run is timed.
    pub started: Option<u32>,
    pub finished: Option<u32>,
    pub checkpoint: usize,
    pub falls: u32,
    /// Ticks the button has been held on the ground.
    pub wind: u32,
    pub grounded: bool,
    /// The tick the marble fell, while it is off.
    fell_at: Option<u32>,
    /// Out of an arena's round, for good.
    pub out: bool,
    /// Who touched it last in an arena, and when; and when it last burst.
    touched: Option<(usize, u32)>,
    burst: Option<u32>,
    /// What its player steers once it is out of sight.
    pub(crate) gremlin: Option<Gremlin>,
}

impl State {
    /// Ticks on the run's clock.
    pub fn clock(&self) -> u32 {
        self.started
            .map_or(0, |s| self.finished.unwrap_or(self.tick) - s)
    }

    pub fn falling(&self) -> bool {
        self.fell_at.is_some()
    }

    /// Out, and fallen out of sight.
    pub fn gone(&self) -> bool {
        self.out && self.fell_at.is_some_and(|at| self.tick - at >= BACK_AFTER)
    }
}

/// A place and a turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Vec3,
    pub turn: Quat,
}

impl Pose {
    /// `t` of the way (0 to 1) from this pose to `to`.
    pub fn toward(self, to: Pose, t: f32) -> Pose {
        Pose {
            at: self.at.lerp(to.at, t),
            turn: self.turn.slerp(to.turn, t),
        }
    }
}

/// The whole simulation at one tick.
pub struct Saved {
    tick: u32,
    states: Vec<State>,
    floor: Option<Floor>,
    world: Vec<u8>,
    shapes: GeometryRegistry,
}

impl Saved {
    pub fn bytes(&self) -> usize {
        self.world.len()
    }
}

pub(crate) struct Marble {
    body: BodyId,
    pub(crate) state: State,
}

pub struct Sim {
    pub(crate) world: World,
    pub(crate) marbles: Vec<Marble>,
    /// The course's; an arena has none.
    hammer: Option<BodyId>,
    pub(crate) floor: Option<Floor>,
    pub(crate) tick: u32,
    /// Whose event it is, and what happened.
    pub(crate) events: Vec<(usize, Event)>,
}

pub(crate) fn bv(p: Vec3) -> BVec3 {
    BVec3 {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

fn gv(p: BVec3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

fn bq(r: Quat) -> BQuat {
    BQuat {
        v: bv(Vec3::new(r.x, r.y, r.z)),
        s: r.w,
    }
}

fn gq(r: BQuat) -> Quat {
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

fn empty_world() -> World {
    let mut def = default_world_def();
    def.gravity = bv(Vec3::new(0.0, 0.0, -GRAVITY));
    // The marble never rests for long, and a sleeping body would answer a push a tick late.
    def.enable_sleep = false;
    World::new(&def)
}

fn add_marbles(world: &mut World, at: impl Iterator<Item = Vec3>) -> Vec<Marble> {
    at.map(|at| Marble {
        body: add_marble(world, at),
        state: State {
            grounded: true,
            ..State::default()
        },
    })
    .collect()
}

/// The hammer's turn at a tick: a pendulum's, from Box3D's own sine.
fn hammer_turn(tick: u32) -> Quat {
    let phase = (tick % course::HAMMER_TICKS) as f32 / course::HAMMER_TICKS as f32;
    let swing = compute_cos_sin(phase * std::f32::consts::TAU).sine * course::HAMMER_SWING;
    let half = compute_cos_sin(swing / 2.0);
    Quat::from_xyzw(0.0, half.sine, 0.0, half.cosine).normalize()
}

impl Default for Sim {
    fn default() -> Self {
        Sim::new()
    }
}

impl Sim {
    /// One marble at the start of the course.
    pub fn new() -> Sim {
        Sim::with(1)
    }

    /// `players` marbles on the start deck: one in the middle, or rows of four.
    pub fn with(players: usize) -> Sim {
        let mut world = empty_world();
        let ground = create_body(&mut world, &default_body_def());
        let mesh = create_mesh(&roads::mesh(), None).expect("the roads make a mesh");
        create_mesh_shape(&mut world, ground, &wood(), &mesh, bv(Vec3::ONE));
        for r in course::rails() {
            let along = r.b - r.a;
            let mut d = default_body_def();
            d.position = bv((r.a + r.b) / 2.0 + Vec3::Z * (course::RAIL_HIGH / 2.0));
            d.rotation = bq(frame(along));
            let body = create_body(&mut world, &d);
            let hull = make_box_hull(along.length() / 2.0, 0.05, course::RAIL_HIGH / 2.0);
            let mut def = wood();
            def.base_material.friction = 0.2;
            def.base_material.restitution = 0.35;
            create_hull_shape(&mut world, body, &def, &hull.base);
        }
        for peg in course::pegs() {
            add_post(&mut world, ground, peg, 0.7);
        }

        let mut d = default_body_def();
        d.type_ = BodyType::Kinematic;
        d.position = bv(course::HAMMER_AXLE);
        d.rotation = bq(hammer_turn(0));
        let hammer = create_body(&mut world, &d);
        let head = Vec3::new(0.0, 0.0, -course::HAMMER_ARM);
        let c = Capsule {
            center1: bv(head - Vec3::X * course::HAMMER_HALF),
            center2: bv(head + Vec3::X * course::HAMMER_HALF),
            radius: course::HAMMER_R,
        };
        let mut def = wood();
        def.base_material.restitution = 0.4;
        create_capsule_shape(&mut world, hammer, &def, &c);

        let starts = (0..players.max(1)).map(|i| course::start(i, players));
        Sim {
            marbles: add_marbles(&mut world, starts),
            world,
            hammer: Some(hammer),
            floor: None,
            tick: 0,
            events: Vec::new(),
        }
    }

    /// `players` marbles in the Knockout arena, for this round of it: each marble that falls is
    /// out, and from `go` the floor falls away. With no round it is only a place to roll about.
    pub fn arena(players: usize, round: Option<u32>) -> Sim {
        let mut world = empty_world();
        let floor = Floor::new(&mut world, round);
        let players = players.max(1);
        let starts = (0..players).map(|i| arena::start(i, players).extend(arena::TOP + MARBLE_R));
        Sim {
            marbles: add_marbles(&mut world, starts),
            world,
            hammer: None,
            floor: Some(floor),
            tick: 0,
            events: Vec::new(),
        }
    }

    /// Where marble `i` of `players` starts here.
    pub fn start(&self, i: usize, players: usize) -> Vec3 {
        match self.is_arena() {
            true => arena::start(i, players).extend(arena::TOP + MARBLE_R),
            false => course::start(i, players),
        }
    }

    pub fn is_arena(&self) -> bool {
        self.floor.is_some()
    }

    /// Ticks until this tile falls, counted below nothing once it has; far off while none does.
    pub fn tile_left(&self, tile: Tile) -> i32 {
        let floor = self.floor.as_ref();
        floor.map_or(i32::MAX, |f| f.left(tile, self.tick))
    }

    pub fn players(&self) -> usize {
        self.marbles.len()
    }

    pub fn state(&self, who: usize) -> &State {
        &self.marbles[who].state
    }

    /// What happened to whom since this was last asked.
    pub fn take_events(&mut self) -> Vec<(usize, Event)> {
        std::mem::take(&mut self.events)
    }

    pub fn marble(&self, who: usize) -> Pose {
        self.pose(self.marbles[who].body)
    }

    /// The hammer's axle and turn; its head hangs `HAMMER_ARM` below.
    pub fn hammer(&self) -> Pose {
        let still = Pose {
            at: course::HAMMER_AXLE,
            turn: Quat::IDENTITY,
        };
        self.hammer.map_or(still, |h| self.pose(h))
    }

    fn pose(&self, body: BodyId) -> Pose {
        let t = body_get_transform(&self.world, body);
        Pose {
            at: gv(t.p),
            turn: gq(t.q),
        }
    }

    /// Starts every clock now: a race's GO. Alone, a clock waits for the first push.
    pub fn go(&mut self) {
        for m in &mut self.marbles {
            m.state.started.get_or_insert(m.state.tick);
        }
        if let Some(floor) = &mut self.floor {
            floor.go(self.tick);
        }
    }

    pub fn velocity(&self, who: usize) -> Vec3 {
        gv(body_get_linear_velocity(
            &self.world,
            self.marbles[who].body,
        ))
    }

    /// The course straight below `from`: the point and which way it faces. None over a drop.
    pub fn below(&self, from: Vec3) -> Option<(Vec3, Vec3)> {
        let mut filter = default_query_filter();
        filter.mask_bits = COURSE;
        let hit = world_cast_ray_closest(
            &self.world,
            bv(from),
            bv(Vec3::new(0.0, 0.0, -12.0)),
            &filter,
        );
        (hit.fraction > 0.0 && hit.shape_id.index1 != 0).then(|| (gv(hit.point), gv(hit.normal)))
    }

    /// The same number wherever the same commands were run.
    pub fn hash(&self) -> u64 {
        self.hash_mischief(hash_world_state(&self.world))
    }

    /// Runs one tick; a marble with no command is left alone.
    pub fn step(&mut self, commands: &[Command]) {
        self.tick += 1;
        if let Some(hammer) = self.hammer {
            let target = Transform {
                p: bv(course::HAMMER_AXLE),
                q: bq(hammer_turn(self.tick)),
            };
            body_set_target_transform(&mut self.world, hammer, target, DT, true);
        }
        self.crumble();
        for who in 0..self.marbles.len() {
            let command = commands.get(who).copied().unwrap_or_default();
            let s = &mut self.marbles[who].state;
            s.tick = self.tick;
            if s.started.is_none() && command != Command::default() {
                s.started = Some(s.tick);
            }
            if s.gone() {
                self.haunt(who, command);
                continue;
            }
            if s.finished.is_none() {
                self.drive(who, command);
            } else {
                self.brake(who);
            }
        }
        self.world.step(DT, SUBSTEPS);
        self.knocks();
        for who in 0..self.marbles.len() {
            self.after_step(who);
        }
    }

    /// The share of its push and brake a marble has where it is: little on grease, whose layer is
    /// to blame if it slides off with nobody else touching it.
    fn grip(&mut self, who: usize) -> f32 {
        let Some(by) = self.greased(self.marble(who).at.truncate()) else {
            return 1.0;
        };
        if !self.is_blamed(who) {
            self.blame(who, by);
        }
        GRIP
    }

    /// Slows a marble, never past a stop.
    fn brake(&mut self, who: usize) {
        if !self.marbles[who].state.grounded {
            return;
        }
        let v = self.velocity(who).truncate();
        let grip = self.grip(who);
        let slow = v.clamp_length_max(BRAKE * grip * DT) / DT;
        self.force(who, -slow * ROLLING);
    }

    fn force(&mut self, who: usize, a: Vec2) {
        let f = bv((a * MARBLE_KG).extend(0.0));
        body_apply_force_to_center(&mut self.world, self.marbles[who].body, f, true);
    }

    fn drive(&mut self, who: usize, command: Command) {
        let push = command.vector();
        let s = &mut self.marbles[who].state;
        if !s.grounded {
            // A button held through the air keeps what it had wound up on the ground.
            if !command.button {
                s.wind = 0;
            }
            self.force(who, push * PUSH * AIR_PUSH);
            return;
        }
        if command.button {
            s.wind = (s.wind + 1).min(WIND_UP);
            self.brake(who);
            return;
        }
        let wind = std::mem::take(&mut s.wind);
        let v = self.velocity(who).truncate();
        let grip = self.grip(who);
        self.force(who, (push * PUSH - v * DRAG) * ROLLING * grip);
        let way = if push.length() > 0.2 { push } else { v };
        if wind >= WIND_LEAST && way.length() > 0.2 {
            let share = (wind - WIND_LEAST) as f32 / (WIND_UP - WIND_LEAST) as f32;
            let speed = BURST.0 + (BURST.1 - BURST.0) * share;
            self.marbles[who].state.burst = Some(self.tick);
            self.kick(who, way.normalize() * speed);
            self.events.push((who, Event::Burst(share)));
        }
    }

    /// Adds this velocity, rolling at the new speed at once, so the road takes none of it back.
    pub(crate) fn kick(&mut self, who: usize, add: Vec2) {
        let add = add.extend(0.0);
        let body = self.marbles[who].body;
        let v = self.velocity(who) + add;
        let w = gv(body_get_angular_velocity(&self.world, body)) + Vec3::Z.cross(add) / MARBLE_R;
        body_set_linear_velocity(&mut self.world, body, bv(v));
        body_set_angular_velocity(&mut self.world, body, bv(w));
    }

    /// Marbles that met in an arena at `speed`, `way` from the first to the second.
    fn shove(&mut self, pair: [usize; 2], way: Vec2, speed: f32) {
        let tick = self.tick;
        let bursting = pair.map(|who| {
            let burst = self.marbles[who].state.burst;
            burst.is_some_and(|at| tick - at < BURSTING)
        });
        let between = (self.marble(pair[0]).at + self.marble(pair[1]).at) / 2.0;
        self.events.push((pair[0], Event::Met(between, speed)));
        for (i, way) in [(0, -way), (1, way)] {
            let (who, by) = (pair[i], pair[1 - i]);
            let extra = if bursting[1 - i] { BURST_SHOVE } else { 0.0 };
            self.kick(who, way * speed * (SHOVE + extra));
            self.blame(who, by);
        }
    }

    /// Whether someone would be credited if `who` fell now.
    pub(crate) fn is_blamed(&self, who: usize) -> bool {
        let touched = self.marbles[who].state.touched;
        touched.is_some_and(|(_, at)| self.tick - at < BLAMED)
    }

    /// If `who` falls soon, it was `by`'s doing.
    pub(crate) fn blame(&mut self, who: usize, by: usize) {
        self.marbles[who].state.touched = Some((by, self.tick));
    }

    /// The hardest knock each marble took this tick.
    fn knocks(&mut self) {
        let mut hardest = vec![0.0f32; self.marbles.len()];
        let mut met = Vec::new();
        for h in world_get_contact_events(&self.world).hit_events.iter() {
            let pair = [h.shape_id_a, h.shape_id_b].map(|shape| {
                let body = shape_get_body(&self.world, shape);
                self.marbles.iter().position(|m| m.body == body)
            });
            for who in pair.into_iter().flatten() {
                hardest[who] = hardest[who].max(h.approach_speed);
            }
            if let [Some(a), Some(b)] = pair {
                met.push(([a, b], gv(h.normal).truncate(), h.approach_speed));
            }
        }
        if self.is_arena() {
            for (pair, way, speed) in met {
                self.shove(pair, way, speed);
            }
        }
        for (who, speed) in hardest.into_iter().enumerate().filter(|(_, s)| *s > 0.0) {
            self.events.push((who, Event::Knock(speed)));
        }
    }

    fn after_step(&mut self, who: usize) {
        if self.marbles[who].state.gone() {
            return;
        }
        let grounded = body_get_contact_data(&self.world, self.marbles[who].body, 16)
            .iter()
            .flat_map(|c| &c.manifolds)
            .any(|m| {
                m.normal.z.abs() > 0.5
                    && m.points[..m.point_count as usize]
                        .iter()
                        .any(|p| p.total_normal_impulse > 0.0)
            });
        let at = self.marble(who).at;
        let (state, events) = (&mut self.marbles[who].state, &mut self.events);
        state.grounded = grounded;
        if let Some(fell) = state.fell_at {
            if state.tick - fell >= BACK_AFTER {
                if state.out {
                    body_disable(&mut self.world, self.marbles[who].body);
                } else {
                    self.put_back(who);
                }
            }
            return;
        }
        let fallen = match &self.floor {
            Some(_) => at.z < arena::OUT,
            None => course::fallen(at),
        };
        if fallen {
            state.fell_at = Some(state.tick);
            state.falls += 1;
            events.push((who, Event::Fell));
            if self.floor.as_ref().is_some_and(Floor::is_round) {
                state.out = true;
                let by = state.touched.filter(|(_, at)| state.tick - at < BLAMED);
                events.push((who, Event::Out(by.map(|(by, _)| by))));
            }
            return;
        }
        if !grounded || self.floor.is_some() {
            return;
        }
        for (i, c) in course::checkpoints().iter().enumerate() {
            let d = at - c.at;
            if i > state.checkpoint
                && d.x.abs() < c.half[0]
                && d.y.abs() < c.half[1]
                && d.z.abs() < 1.0
            {
                state.checkpoint = i;
                events.push((who, Event::Checkpoint(i)));
            }
        }
        let ring = at - course::RING;
        if state.finished.is_none()
            && ring.y < 0.0
            && ring.x.abs() < course::RING_R
            && ring.z.abs() < 2.0
        {
            state.finished = Some(state.tick);
            events.push((who, Event::Finish));
        }
    }

    /// Back to the last checkpoint, or beside it if another marble stands there.
    fn put_back(&mut self, who: usize) {
        let home = match &self.floor {
            Some(_) => arena::start(who, self.marbles.len()).extend(arena::TOP),
            None => course::checkpoints()[self.marbles[who].state.checkpoint].at,
        };
        let free = |at: Vec3| {
            (0..self.marbles.len())
                .all(|o| o == who || self.marble(o).at.distance(at) > 2.0 * MARBLE_R + 0.05)
        };
        let step = 2.0 * MARBLE_R + 0.1;
        let at = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
            .iter()
            .map(|(x, y)| home + Vec3::new(x * step, y * step, MARBLE_R))
            .find(|at| free(*at))
            .unwrap_or(home + Vec3::Z * (3.0 * MARBLE_R));
        let body = self.marbles[who].body;
        body_set_transform(&mut self.world, body, bv(at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(Vec3::ZERO));
        body_set_angular_velocity(&mut self.world, body, bv(Vec3::ZERO));
        self.marbles[who].state.fell_at = None;
        self.marbles[who].state.wind = 0;
        self.events.push((who, Event::Back));
    }

    /// The whole simulation as it is now.
    pub fn save(&self) -> Saved {
        let mut shapes = GeometryRegistry::new();
        let mut buffer = RecBuffer::new();
        serialize_world(&self.world, &mut buffer, &mut shapes);
        Saved {
            tick: self.tick,
            states: self.marbles.iter().map(|m| m.state).collect(),
            floor: self.floor.clone(),
            world: buffer.data,
            shapes,
        }
    }

    /// Goes back to `saved`. False, with nothing changed, if it cannot be read.
    pub fn restore(&mut self, saved: &Saved) -> bool {
        if saved.states.len() != self.marbles.len() || saved.floor.is_some() != self.is_arena() {
            return false;
        }
        let mut slots = saved.shapes.to_slots();
        let mut world = World::new(&default_world_def());
        if !deserialize_into_shell(&saved.world, &mut world, &mut slots) {
            return false;
        }
        self.world = world;
        self.tick = saved.tick;
        self.floor.clone_from(&saved.floor);
        for (marble, state) in self.marbles.iter_mut().zip(&saved.states) {
            marble.state = *state;
        }
        self.events.clear();
        true
    }

    /// Puts a marble somewhere, moving and rolling at `velocity`: for tests.
    pub fn place(&mut self, who: usize, at: Vec3, velocity: Vec3) {
        let body = self.marbles[who].body;
        let spin = Vec3::Z.cross(velocity) / MARBLE_R;
        body_set_transform(&mut self.world, body, bv(at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(velocity));
        body_set_angular_velocity(&mut self.world, body, bv(spin));
    }
}

/// A marble at `at`, at rest.
pub(crate) fn add_marble(world: &mut World, at: Vec3) -> BodyId {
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
    def.enable_hit_events = true;
    create_sphere_shape(world, body, &def, &ball);
    body
}
