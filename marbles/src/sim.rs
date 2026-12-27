//! Marbles on a course or in the Knockout arena, moved in numbered ticks of a sixtieth of a
//! second. A tick's only input is one `Command` of whole numbers for each marble, and nothing here
//! reads a clock, a random number or the platform's trigonometry, so the same commands give the same run, bit for bit, on every
//! machine; `Sim::hash` is how a test (and later a server) checks that. `Sim::save` and
//! `Sim::restore` go back to an earlier tick, which is what a networked game will do when a
//! correction arrives.
//! How a marble answers its player is in `rolling`, what happens when two things meet in
//! `knocks`, and the saved tick in `saved`.

use box3d_rust::body::{
    body_disable, body_get_contact_data, body_get_linear_velocity, body_get_transform,
    body_set_angular_velocity, body_set_linear_velocity, body_set_transform, create_body,
};
use box3d_rust::hull::make_box_hull;
use box3d_rust::mesh::create_mesh;
use box3d_rust::shape::{create_hull_shape, create_mesh_shape};
use box3d_rust::types::{default_body_def, default_query_filter};
use box3d_rust::world::{world_cast_ray_closest, World};
use box3d_rust::{BodyId, ShapeId};
use glam::{Quat, Vec2, Vec3};

use crate::arena::{self, Tile};
use crate::climb::Climb;
use crate::course::{self, Course, Map, Peg, Surface, MARBLE_R};
use crate::floor::Floor;
use crate::fuse::Fuse;
use crate::knocks::BLAMED;
use crate::pack::Pack;
use crate::paint::Paint;
use crate::physics::{add_marble, add_post, bq, bv, empty_world, frame, gq, gv, wood, COURSE};
use crate::pitch::{Contest, Pitch};
use crate::roads;
use crate::steel::{Held, Lie};
use crate::toys;

pub use crate::rolling::WIND_UP;
pub use crate::saved::Saved;
pub use crate::state::{Command, Event, Ground, Pose, State};

/// Ticks a second.
pub const HZ: u32 = 60;
pub const DT: f32 = 1.0 / HZ as f32;
const SUBSTEPS: i32 = 4;

/// How fast jelly throws a marble up, m/s.
const THROW: f32 = 5.5;
/// Ticks from falling to being put back.
pub(crate) const BACK_AFTER: u32 = 40;

pub(crate) struct Marble {
    pub(crate) body: BodyId,
    pub(crate) shape: ShapeId,
    pub(crate) state: State,
}

pub struct Sim {
    pub(crate) world: World,
    pub(crate) marbles: Vec<Marble>,
    /// None in an arena.
    pub(crate) course: Option<&'static Course>,
    /// The course's, in its order.
    toys: Vec<BodyId>,
    /// When each was last set off, if it is a glove (`windup`).
    pub(crate) set_off: Vec<Option<u32>>,
    pub(crate) bumpers: Vec<(ShapeId, Peg)>,
    pub(crate) floor: Option<Floor>,
    /// Where teams play (`pitch`).
    pub(crate) pitch: Option<Pitch>,
    /// The burning one, in Short Fuse (`fuse`).
    pub(crate) fuse: Option<Fuse>,
    /// What is on the floor, in Wet Paint (`paint`).
    pub(crate) paint: Option<Paint>,
    /// Whether everyone is on one cord (`tether`).
    pub(crate) tied: bool,
    /// The big ball and its hill, in The Big One (`climb`).
    pub(crate) climb: Option<Climb>,
    /// Whether everyone is kept on one picture (`pack`).
    pub(crate) pack: Option<Pack>,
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
        // One mesh for every bar: a body for each made a level's steel dear to save and restore.
        if let Some(lips) = roads::lips(course) {
            let mesh = create_mesh(&lips, None).expect("the bars make a mesh");
            let mut def = wood();
            def.base_material.friction = 0.1;
            def.base_material.restitution = 0.2;
            create_mesh_shape(&mut world, ground, &def, &mesh, bv(Vec3::ONE));
        }
        let bumpers = (course.pegs.iter())
            .map(|peg| (add_post(&mut world, ground, peg.at, 0.7), *peg))
            .filter(|(_, peg)| peg.kick > 0.0)
            .collect();
        let toys = course.toys.iter().map(|t| t.add(&mut world)).collect();
        course.toys.iter().for_each(|t| t.add_still(&mut world));
        let starts = (0..players.max(1)).map(|i| course.start(i, players));
        Sim {
            marbles: add_marbles(&mut world, starts),
            world,
            course: Some(course),
            toys,
            set_off: vec![None; course.toys.len()],
            bumpers,
            floor: None,
            pitch: None,
            fuse: None,
            paint: None,
            tied: false,
            climb: None,
            pack: None,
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
            set_off: Vec::new(),
            bumpers: Vec::new(),
            floor: Some(floor),
            pitch: None,
            fuse: None,
            paint: None,
            tied: false,
            climb: None,
            pack: None,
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
            set_off: Vec::new(),
            bumpers: Vec::new(),
            floor: None,
            pitch: Some(pitch),
            fuse: None,
            paint: None,
            tied: false,
            climb: None,
            pack: None,
            tick: 0,
            events: Vec::new(),
        }
    }

    /// Where marble `i` of `players` starts here.
    pub fn start(&self, i: usize, players: usize) -> Vec3 {
        if let Some(climb) = &self.climb {
            return climb.hill.start(i, players);
        }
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
        if let Some(climb) = &mut self.climb {
            climb.live = true;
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

    /// The steel that holds a marble, if any does.
    pub fn held(&self, who: usize) -> Option<Held> {
        self.course?.held(self.marble(who).at)
    }

    /// What a marble rolls on, to the ear.
    pub fn ground(&self, who: usize) -> Ground {
        if self.held(who).is_some() {
            return Ground::Tin;
        }
        let road = self.course.and_then(|c| c.under(self.marble(who).at));
        match road.map(|r| r.surface) {
            Some(Surface::Belt(_)) => Ground::Tin,
            Some(Surface::Glass) => Ground::Glass,
            _ => Ground::Wood,
        }
    }

    /// How the world lies for a marble: flat, unless steel holds it.
    pub(crate) fn lie(&self, who: usize) -> Lie {
        self.held(who).map_or(Lie::FLAT, |h| h.lie())
    }

    /// How fast a marble goes along what it is on, as its player steers it.
    pub fn pace(&self, who: usize) -> Vec2 {
        self.lie(who).lay(self.velocity(who))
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

    /// Runs one tick; a marble with no command is left alone.
    pub fn step(&mut self, commands: &[Command]) {
        self.tick += 1;
        self.trip();
        let toys = self.course.iter().flat_map(|c| &c.toys);
        for ((body, toy), set_off) in self.toys.iter().zip(toys).zip(&self.set_off) {
            toys::drive(&mut self.world, *body, toy.pose(self.tick, *set_off));
        }
        self.crumble();
        self.empower();
        self.contest();
        self.burn();
        self.haul();
        self.uphill();
        self.keep_up();
        for who in 0..self.marbles.len() {
            let command = commands.get(who).copied().unwrap_or_default();
            let s = &mut self.marbles[who].state;
            s.tick = self.tick;
            if s.started.is_none() && command != Command::default() {
                s.started = Some(s.tick);
            }
            if self.climb.is_some() && command != Command::default() {
                self.bring_up(who);
            }
            let s = &mut self.marbles[who].state;
            if s.bubble.is_some() {
                self.float(who);
                continue;
            }
            if s.gone() {
                self.haunt(who, command);
                continue;
            }
            self.cling(who);
            if self.marbles[who].state.finished.is_none() {
                self.drive(who, command);
            } else {
                self.park(who);
            }
        }
        self.wallop();
        self.world.step(DT, SUBSTEPS);
        self.knocks();
        for who in 0..self.marbles.len() {
            self.after_step(who);
        }
    }

    fn after_step(&mut self, who: usize) {
        if self.marbles[who].state.gone() {
            return;
        }
        let up = self.lie(who).up;
        let grounded = body_get_contact_data(&self.world, self.marbles[who].body, 16)
            .iter()
            .flat_map(|c| &c.manifolds)
            .any(|m| {
                gv(m.normal).dot(up).abs() > 0.5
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
            && self.climb.is_none()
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
        let checkpoint = self.marbles[who].state.checkpoint;
        let home = match (self.course, self.hill()) {
            (_, Some(hill)) => hill.back(checkpoint),
            (None, _) => self.standing(self.start(who, self.marbles.len())) - Vec3::Z * MARBLE_R,
            (Some(course), _) => course.checkpoints[checkpoint].at,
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

    /// Puts a marble somewhere, moving and rolling at `velocity`: for tests.
    pub fn place(&mut self, who: usize, at: Vec3, velocity: Vec3) {
        let body = self.marbles[who].body;
        let spin = Vec3::Z.cross(velocity) / MARBLE_R;
        body_set_transform(&mut self.world, body, bv(at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(velocity));
        body_set_angular_velocity(&mut self.world, body, bv(spin));
    }
}
