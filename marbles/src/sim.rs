//! Marbles on a course or in the Knockout arena, moved in numbered ticks of a sixtieth of a
//! second. A tick's only input is one `Command` of whole numbers for each marble, and nothing here
//! reads a clock, a random number or the platform's trigonometry, so the same commands give the same run, bit for bit, on every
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
    body_set_linear_velocity, body_set_transform, create_body,
};
use box3d_rust::hull::make_box_hull;
use box3d_rust::mesh::create_mesh;
use box3d_rust::recording::hash_world_state;
use box3d_rust::recording::snapshot::{deserialize_into_shell, serialize_world};
use box3d_rust::recording::{GeometryRegistry, RecBuffer};
use box3d_rust::shape::{create_hull_shape, create_mesh_shape, shape_get_body};
use box3d_rust::types::{default_body_def, default_query_filter, default_world_def};
use box3d_rust::world::{world_cast_ray_closest, world_get_contact_events, World};
use box3d_rust::{BodyId, ShapeId};
use glam::{Quat, Vec2, Vec3};

use crate::arena::{self, Tile};
use crate::course::{self, Course, Map, Peg, Surface, MARBLE_R};
use crate::floor::Floor;
use crate::fuse::{self, Fuse};
use crate::gremlin::GRIP;
use crate::paint::Paint;
use crate::physics::{
    add_marble, add_post, bq, bv, empty_world, frame, gq, gv, wood, COURSE, MARBLE_KG,
};
use crate::pitch::{self, Contest, Pitch};
use crate::power::{self, Power};
use crate::roads;
use crate::toys;

pub use crate::state::{Command, Event, Pose, State};

/// Ticks a second.
pub const HZ: u32 = 60;
pub const DT: f32 = 1.0 / HZ as f32;
const SUBSTEPS: i32 = 4;

/// A full push speeds a rolling marble up by this, m/s².
const PUSH: f32 = 9.0;
/// The share of that in the air.
const AIR_PUSH: f32 = 0.3;
/// Drag on the ground, per second: with `PUSH`, a top speed of 7.5 m/s on the flat.
const DRAG: f32 = 1.2;
/// The same on a platform, which takes its marbles with it.
const CARRY: f32 = 5.0;
/// The share of its push and brake a marble has on glass.
const GLASS: f32 = 0.45;
/// How fast jelly throws a marble up, m/s.
const THROW: f32 = 5.5;
/// The brake, m/s².
const BRAKE: f32 = 13.0;
/// Ticks of holding for a full burst, and the least that bursts at all.
pub const WIND_UP: u32 = 40;
const WIND_LEAST: u32 = 8;
/// A burst's added speed, m/s: at the least hold and at a full one.
const BURST: (f32, f32) = (1.5, 6.0);
/// Rolling, a solid ball's force moves 7/5 of its mass.
const ROLLING: f32 = 1.4;
/// Ticks from falling to being put back.
pub(crate) const BACK_AFTER: u32 = 40;

/// In the arena marbles throw each other harder than glass would: this much of the speed they met
/// at is added to each, and this much more to whoever is hit by a burst.
const SHOVE: f32 = 0.55;
const BURST_SHOVE: f32 = 0.6;
/// Ticks a burst counts for, and that a touch counts as the reason for a fall.
pub(crate) const BURSTING: u32 = 30;
const BLAMED: u32 = 180;

/// The whole simulation at one tick.
pub struct Saved {
    tick: u32,
    /// Where it was: a tick of one course means nothing on another.
    course: Option<&'static Course>,
    states: Vec<State>,
    floor: Option<Floor>,
    pitch: Option<Pitch>,
    fuse: Option<Fuse>,
    paint: Option<Paint>,
    tied: bool,
    world: Vec<u8>,
    shapes: GeometryRegistry,
}

impl Saved {
    pub fn bytes(&self) -> usize {
        self.world.len()
    }
}

pub(crate) struct Marble {
    pub(crate) body: BodyId,
    pub(crate) shape: ShapeId,
    pub(crate) state: State,
}

pub struct Sim {
    pub(crate) world: World,
    pub(crate) marbles: Vec<Marble>,
    /// None in an arena.
    course: Option<&'static Course>,
    /// The course's, in its order.
    toys: Vec<BodyId>,
    bumpers: Vec<(ShapeId, Peg)>,
    pub(crate) floor: Option<Floor>,
    /// Where teams play (`pitch`).
    pub(crate) pitch: Option<Pitch>,
    /// The burning one, in Short Fuse (`fuse`).
    pub(crate) fuse: Option<Fuse>,
    /// What is on the floor, in Wet Paint (`paint`).
    pub(crate) paint: Option<Paint>,
    /// Whether everyone is on one cord (`tether`).
    pub(crate) tied: bool,
    pub(crate) tick: u32,
    /// Whose event it is, and what happened.
    pub(crate) events: Vec<(usize, Event)>,
}

fn add_marbles(world: &mut World, at: impl Iterator<Item = Vec3>) -> Vec<Marble> {
    at.map(|at| {
        let (body, shape) = add_marble(world, at);
        let state = State {
            grounded: true,
            ..State::default()
        };
        Marble { body, shape, state }
    })
    .collect()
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

    /// `players` marbles on Timber Run.
    pub fn with(players: usize) -> Sim {
        Sim::on(Map::Timber, players)
    }

    /// `players` marbles on a course's start deck: one in the middle, or rows of four.
    pub fn on(map: Map, players: usize) -> Sim {
        Sim::along(map.course(), players)
    }

    /// `players` marbles at the start of this course, which may be a level's (`level`).
    pub fn along(course: &'static Course, players: usize) -> Sim {
        let mut world = empty_world();
        let ground = create_body(&mut world, &default_body_def());
        let mesh = create_mesh(&roads::mesh(course), None).expect("the roads make a mesh");
        create_mesh_shape(&mut world, ground, &wood(), &mesh, bv(Vec3::ONE));
        let ropes = course.bridges.iter().flat_map(|b| b.ropes());
        for r in course.rails.iter().copied().chain(ropes) {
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
        let bumpers = (course.pegs.iter())
            .map(|peg| (add_post(&mut world, ground, peg.at, 0.7), *peg))
            .filter(|(_, peg)| peg.kick > 0.0)
            .collect();
        let toys = course.toys.iter().map(|t| t.add(&mut world)).collect();
        let starts = (0..players.max(1)).map(|i| course.start(i, players));
        Sim {
            marbles: add_marbles(&mut world, starts),
            world,
            course: Some(course),
            toys,
            bumpers,
            floor: None,
            pitch: None,
            fuse: None,
            paint: None,
            tied: false,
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
            course: None,
            toys: Vec::new(),
            bumpers: Vec::new(),
            floor: Some(floor),
            pitch: None,
            fuse: None,
            paint: None,
            tied: false,
            tick: 0,
            events: Vec::new(),
        }
    }

    /// `players` marbles in two teams on this contest's pitch. Nothing counts until `go`.
    pub fn pitch(contest: Contest, players: usize) -> Sim {
        let mut world = empty_world();
        let pitch = Pitch::new(&mut world, contest);
        let players = players.max(1);
        let starts = (0..players).map(|i| contest.start(i, players));
        Sim {
            marbles: add_marbles(&mut world, starts),
            world,
            course: None,
            toys: Vec::new(),
            bumpers: Vec::new(),
            floor: None,
            pitch: Some(pitch),
            fuse: None,
            paint: None,
            tied: false,
            tick: 0,
            events: Vec::new(),
        }
    }

    /// Where marble `i` of `players` starts here.
    pub fn start(&self, i: usize, players: usize) -> Vec3 {
        match (self.course, &self.pitch) {
            (Some(course), _) => course.start(i, players),
            (_, Some(pitch)) => pitch.contest.start(i, players),
            _ => arena::start(i, players).extend(arena::TOP + MARBLE_R),
        }
    }

    pub fn is_arena(&self) -> bool {
        self.floor.is_some() || self.pitch.is_some()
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

    /// Where the course's toys are, in its order.
    pub fn toys(&self) -> Vec<Pose> {
        self.toys.iter().map(|t| self.pose(*t)).collect()
    }

    pub(crate) fn pose(&self, body: BodyId) -> Pose {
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
        if let Some(fuse) = &mut self.fuse {
            fuse.go(self.tick);
        }
        if let Some(paint) = &mut self.paint {
            paint.live = true;
        }
        if let Some(pitch) = &mut self.pitch {
            pitch.live.get_or_insert(self.tick);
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
        let hash = self.hash_mischief(hash_world_state(&self.world));
        let hash = self.hash_pitch(self.hash_powers(hash));
        self.hash_paint(self.hash_fuse(hash))
    }

    /// Runs one tick; a marble with no command is left alone.
    pub fn step(&mut self, commands: &[Command]) {
        self.tick += 1;
        for (body, toy) in self
            .toys
            .iter()
            .zip(self.course.iter().flat_map(|c| &c.toys))
        {
            toys::drive(&mut self.world, *body, toy, self.tick);
        }
        self.crumble();
        self.empower();
        self.contest();
        self.burn();
        self.haul();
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
                self.park(who);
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
        if self.surface(who) == Surface::Glass {
            return GLASS;
        }
        let Some(by) = self.greased(self.marble(who).at.truncate()) else {
            return 1.0;
        };
        if !self.is_blamed(who) {
            self.blame(who, by);
        }
        GRIP
    }

    /// What the road under a marble does to it.
    fn surface(&self, who: usize) -> Surface {
        let road = self.course.and_then(|c| c.under(self.marble(who).at));
        road.map_or(Surface::Grip, |r| r.surface)
    }

    /// How fast the floor under a marble moves, and how firmly it takes the marble along.
    fn flow(&self, who: usize) -> (Vec2, f32) {
        let at = self.marble(who).at;
        let mut toys = self.course.iter().flat_map(|c| &c.toys);
        if let Some(flow) = toys.find_map(|t| t.carries(at, self.tick)) {
            return (flow, CARRY);
        }
        match self.surface(who) {
            Surface::Belt(flow) => (flow, DRAG),
            _ => (Vec2::ZERO, DRAG),
        }
    }

    /// Rolls a marble that has finished out of the way of the rest, to its place in a row behind
    /// the ring: the first two to the ends, the last to the middle.
    fn park(&mut self, who: usize) {
        let Some(course) = self.course.filter(|_| self.marbles.len() > 1) else {
            return self.brake(who);
        };
        let came = |i: usize| self.marbles[i].state.finished.map(|t| (t, i));
        let place = (0..self.marbles.len())
            .filter(|i| came(*i).is_some_and(|c| Some(c) < came(who)))
            .count();
        let out = 2.7 - (place / 2) as f32 * 0.77;
        let side = if place % 2 == 0 { -out } else { out };
        let to = course.ring.truncate() + Vec2::new(side, -1.55);
        let off = to - self.marble(who).at.truncate();
        let want = (off * 3.0).clamp_length_max(3.0);
        let push = (want - self.velocity(who).truncate()) * 5.0;
        if self.marbles[who].state.grounded {
            self.force(who, push.clamp_length_max(BRAKE) * ROLLING);
        }
    }

    /// Slows a marble, never past a stop.
    fn brake(&mut self, who: usize) {
        if !self.marbles[who].state.grounded {
            return;
        }
        let v = self.velocity(who).truncate() - self.flow(who).0;
        let grip = self.grip(who);
        let slow = v.clamp_length_max(BRAKE * grip * DT) / DT;
        self.force(who, -slow * ROLLING);
    }

    pub(crate) fn force(&mut self, who: usize, a: Vec2) {
        let f = bv((a * MARBLE_KG).extend(0.0));
        body_apply_force_to_center(&mut self.world, self.marbles[who].body, f, true);
    }

    fn drive(&mut self, who: usize, command: Command) {
        let power = self.power(who);
        let faster = if self.is_lit(who) { fuse::FASTER } else { 1.0 };
        let push = command.vector() * power.map_or(1.0, Power::push) * faster * self.wet(who);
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
        let (flow, drag) = self.flow(who);
        self.force(who, (push * PUSH - (v - flow) * drag) * ROLLING * grip);
        let way = if push.length() > 0.2 { push } else { v };
        if wind >= WIND_LEAST && way.length() > 0.2 {
            let share = (wind - WIND_LEAST) as f32 / (WIND_UP - WIND_LEAST) as f32;
            let speed = BURST.0 + (BURST.1 - BURST.0) * share;
            self.marbles[who].state.burst = Some(self.tick);
            self.kick(who, way.normalize() * speed);
            if power == Some(Power::Rubber) {
                let up = self.velocity(who).with_z(power::HOP * (0.6 + 0.4 * share));
                body_set_linear_velocity(&mut self.world, self.marbles[who].body, bv(up));
            }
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
            let mut share = power::shove(self.power(by), self.power(who));
            let teams = self.pitch.is_some() && self.paint.is_none();
            if teams && pitch::team(by) == pitch::team(who) {
                share *= pitch::FRIENDLY;
            }
            self.kick(who, way * speed * (SHOVE + extra) * share);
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
        let mut balls = Vec::new();
        let ball = self.pitch.as_ref().and_then(|p| p.ball_shape());
        let mut kicked: Vec<(usize, Peg)> = Vec::new();
        for h in world_get_contact_events(&self.world).hit_events.iter() {
            let pair = [h.shape_id_a, h.shape_id_b].map(|shape| {
                let body = shape_get_body(&self.world, shape);
                self.marbles.iter().position(|m| m.body == body)
            });
            if let Some(who) = pair.into_iter().flatten().next() {
                let peg = self
                    .bumpers
                    .iter()
                    .find(|(s, _)| [h.shape_id_a, h.shape_id_b].contains(s));
                kicked.extend(peg.map(|(_, peg)| (who, *peg)));
            }
            if let (Some(who), true) = (
                pair.into_iter().flatten().next(),
                ball.is_some_and(|b| [h.shape_id_a, h.shape_id_b].contains(&b)),
            ) {
                balls.push((who, h.approach_speed));
            }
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
                self.jolt(pair, speed);
            }
        }
        for (who, speed) in balls {
            self.strike(who, speed);
        }
        for (who, peg) in kicked {
            let way = (self.marble(who).at - peg.at)
                .truncate()
                .normalize_or_zero();
            self.kick(who, way * peg.kick);
            self.events.push((who, Event::Bumped(peg.at)));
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
                    self.put_out(who);
                } else {
                    self.put_back(who);
                }
            }
            return;
        }
        let fallen = match self.course {
            None => at.z < arena::OUT,
            Some(course) => course.fallen(at),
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
            self.drag_down(who);
            return;
        }
        let Some(course) = self.course.filter(|_| grounded) else {
            return;
        };
        let mut reached = None;
        for (i, c) in course.checkpoints.iter().enumerate() {
            let d = at - c.at;
            if i > state.checkpoint
                && d.x.abs() < c.half[0]
                && d.y.abs() < c.half[1]
                && d.z.abs() < 1.0
            {
                reached = Some(i);
            }
        }
        if let Some(i) = reached {
            state.checkpoint = i;
            events.push((who, Event::Checkpoint(i)));
            self.share(who, i);
        }
        let (state, events) = (&mut self.marbles[who].state, &mut self.events);
        let ring = at - course.ring;
        if state.finished.is_none()
            && ring.y < 0.0
            && ring.x.abs() < course::RING_R
            && ring.z.abs() < 2.0
        {
            state.finished = Some(state.tick);
            events.push((who, Event::Finish));
        }
        let jelly = course
            .under(at)
            .is_some_and(|r| r.surface == Surface::Jelly);
        let v = self.velocity(who);
        if jelly && v.z < 1.0 {
            let body = self.marbles[who].body;
            body_set_linear_velocity(&mut self.world, body, bv(v.with_z(THROW)));
            self.marbles[who].state.grounded = false;
            self.events.push((who, Event::Bounced));
        }
    }

    /// Takes the marble of a player who is out from the world.
    pub(crate) fn put_out(&mut self, who: usize) {
        body_disable(&mut self.world, self.marbles[who].body);
    }

    /// Back to the last checkpoint, or beside it if another marble stands there.
    pub(crate) fn put_back(&mut self, who: usize) {
        let home = match self.course {
            None => self.standing(self.start(who, self.marbles.len())) - Vec3::Z * MARBLE_R,
            Some(course) => course.checkpoints[self.marbles[who].state.checkpoint].at,
        };
        let free = |at: Vec3| {
            (0..self.marbles.len())
                .all(|o| o == who || self.marble(o).at.distance(at) > 2.0 * MARBLE_R + 0.05)
        };
        let step = 2.0 * MARBLE_R + 0.1;
        let at = [
            (0.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (-1.0, 0.0),
            (0.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
            (1.0, -1.0),
        ]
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

    /// `at`, or in an arena whose floor has gone from there, the nearest that will stay.
    fn standing(&self, at: Vec3) -> Vec3 {
        let stays = |t: &Tile| self.tile_left(*t) > arena::WARNING as i32;
        if self.floor.is_none() || arena::under(at.truncate()).is_some_and(|t| stays(&t)) {
            return at;
        }
        let far = |t: &Tile| t.middle().distance_squared(at.truncate());
        let near = arena::tiles().filter(stays);
        let near = near.min_by(|a, b| far(a).total_cmp(&far(b)));
        near.map_or(at, |t| t.middle().extend(at.z))
    }

    /// The whole simulation as it is now.
    pub fn save(&self) -> Saved {
        let mut shapes = GeometryRegistry::new();
        let mut buffer = RecBuffer::new();
        serialize_world(&self.world, &mut buffer, &mut shapes);
        Saved {
            tick: self.tick,
            course: self.course,
            states: self.marbles.iter().map(|m| m.state).collect(),
            floor: self.floor.clone(),
            pitch: self.pitch.clone(),
            fuse: self.fuse.clone(),
            paint: self.paint.clone(),
            tied: self.tied,
            world: buffer.data,
            shapes,
        }
    }

    /// Goes back to `saved`. False, with nothing changed, if it cannot be read.
    pub fn restore(&mut self, saved: &Saved) -> bool {
        let place = |c: Option<&'static Course>| c.map(std::ptr::from_ref);
        let kind = |s: &Option<Pitch>| s.as_ref().map(|p| p.contest);
        let same = saved.states.len() == self.marbles.len()
            && place(saved.course) == place(self.course)
            && saved.floor.is_some() == self.floor.is_some()
            && saved.tied == self.tied
            && saved.fuse.is_some() == self.fuse.is_some()
            && kind(&saved.pitch) == kind(&self.pitch);
        if !same {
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
        self.pitch.clone_from(&saved.pitch);
        self.fuse.clone_from(&saved.fuse);
        self.paint.clone_from(&saved.paint);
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
