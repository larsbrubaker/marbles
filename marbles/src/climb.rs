//! The Big One in the physics: everyone pushes one enormous ball up a `hill` to its cradle. It
//! rolls back on a slope, so somebody holds it; once it is on a flat deck posts come up behind it
//! and it keeps what it has won. A drawbridge comes down when somebody rolls on the button across
//! the gap, and down some of the climbs come small balls that knock it back unless they are met.
//! The ball weighs by how many push it, so one player alone can do it too.

use box3d_rust::body::{
    body_apply_force_to_center, body_disable, body_enable, body_get_linear_velocity,
    body_get_mass_data, body_set_angular_velocity, body_set_linear_velocity, body_set_mass_data,
    body_set_target_transform, body_set_transform, create_body,
};
use box3d_rust::geometry::{Capsule, Sphere};
use box3d_rust::hull::{make_box_hull, make_offset_box_hull};
use box3d_rust::math_functions::compute_cos_sin;
use box3d_rust::shape::{create_capsule_shape, create_hull_shape, create_sphere_shape};
use box3d_rust::types::{default_body_def, default_shape_def, BodyType};
use box3d_rust::world::World;
use box3d_rust::{BodyId, Transform};
use glam::{Quat, Vec3};

use crate::course::PEG_R;
use crate::hill::{near, Gate, Hill, Rest, BIG_R, BOARD_HALF, BOARD_THICK, GAP, LOG_R, REST};
use crate::physics::{bq, bv, frame, gv, wood, BIG_ONLY, COURSE, MARBLE};
use crate::sim::{Pose, Sim, DT};
use crate::state::Event;

/// What the ball weighs for one player, and how much more for each other, in marbles.
const BIG_KG: f32 = 1.5;
const EACH_KG: f32 = 0.6;
/// How near a marble counts as pushing it, and how far off is left behind.
const BY: f32 = 1.9;
pub(crate) const BEHIND: f32 = 14.0;
/// It is slick, or it and a marble behind it would grind to a stop against each other. It still
/// grips the road enough to roll.
const SLICK: f32 = 0.04;
const LOG_KG: f32 = 1.4;
/// Ticks a drawbridge takes to come down, and the posts to come up.
pub const LOWER: u32 = 45;
const RISE: u32 = 18;
/// How far down the posts wait.
const SUNK: f32 = 1.2;
/// The posts stand this far in from the edge the ball came over, and to each side.
const STOP_IN: f32 = 0.55;
pub(crate) const STOPS: [f32; 2] = [-0.78, 0.78];
/// How near the button counts as on it.
const ON_BUTTON: f32 = 0.75;
/// Ticks between two balls down a climb, and how long one lasts at most.
const EVERY: u32 = 260;
const LASTS: u32 = 480;
/// How many can be about at once.
const LOGS: usize = 3;
/// How hard a dish pulls, for each metre from its middle.
const DISH: f32 = 2.5;
/// Within this of the cradle's middle it pulls the ball in, and within this it is home.
const PULLS: f32 = 1.3;
const HOME: f32 = 0.25;

#[derive(Clone)]
pub(crate) struct Climb {
    pub hill: &'static Hill,
    big: BodyId,
    kg: f32,
    gates: Vec<BodyId>,
    /// The tick each gate's button was rolled on.
    opened: Vec<Option<u32>>,
    /// A pair of posts for each rest but the start.
    stops: Vec<BodyId>,
    /// The furthest rest the ball has got to, and the tick it did.
    pub reached: usize,
    since: u32,
    logs: Vec<BodyId>,
    /// The tick each came, while it is about.
    came: Vec<Option<u32>>,
    sent: u32,
    pub home: Option<u32>,
    pub live: bool,
}

fn round(world: &mut World, at: Vec3, r: f32, kg: f32, friction: f32) -> BodyId {
    let mut d = default_body_def();
    d.type_ = BodyType::Dynamic;
    d.position = bv(at);
    d.is_bullet = true;
    d.allow_fast_rotation = true;
    d.angular_damping = 0.25;
    let body = create_body(world, &d);
    let ball = Sphere {
        center: bv(Vec3::ZERO),
        radius: r,
    };
    let mut def = default_shape_def();
    def.density = kg / (4.0 / 3.0 * std::f32::consts::PI * r.powi(3));
    def.base_material.friction = friction;
    def.base_material.restitution = 0.1;
    // Of the marbles' kind, so nobody's glass shows it as the floor.
    def.filter.category_bits = MARBLE;
    def.filter.mask_bits = COURSE | MARBLE | BIG_ONLY;
    def.enable_hit_events = true;
    create_sphere_shape(world, body, &def, &ball);
    body
}

fn still(world: &mut World, pose: Pose) -> BodyId {
    let mut d = default_body_def();
    d.type_ = BodyType::Kinematic;
    d.position = bv(pose.at);
    d.rotation = bq(pose.turn);
    create_body(world, &d)
}

/// The ball's, for this many beside it.
fn weight(pushing: usize) -> f32 {
    BIG_KG + EACH_KG * (pushing.max(1) - 1) as f32
}

/// 0 to 1, easing off at both ends.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A drawbridge `down` of the way from standing to lying. Its own x is along it from the hinge,
/// and its top is what is rolled on.
fn board(gate: &Gate, down: f32) -> Pose {
    let up = (1.0 - ease(down)) * std::f32::consts::FRAC_PI_2;
    let half = compute_cos_sin(-up / 2.0);
    let tip = Quat::from_xyzw(0.0, half.sine, 0.0, half.cosine);
    Pose {
        at: gate.hinge,
        turn: (frame(gate.way.extend(0.0)) * tip).normalize(),
    }
}

/// The posts behind a rest, `up` of the way.
fn posts(rest: &Rest, up: f32) -> Pose {
    let edge = rest.middle.truncate() - rest.way * (REST / 2.0 - STOP_IN);
    Pose {
        at: edge.extend(rest.middle.z - SUNK * (1.0 - ease(up))),
        turn: frame(rest.way.extend(0.0)),
    }
}

impl Climb {
    fn new(world: &mut World, hill: &'static Hill, players: usize) -> Climb {
        const HIGH: f32 = 2.4;
        for r in &hill.guards {
            let along = r.b - r.a;
            let mut d = default_body_def();
            d.position = bv((r.a + r.b) / 2.0 + Vec3::Z * (HIGH / 2.0));
            d.rotation = bq(frame(along));
            let body = create_body(world, &d);
            let hull = make_box_hull(along.length() / 2.0, 0.05, HIGH / 2.0);
            let mut def = wood();
            def.filter.category_bits = BIG_ONLY;
            def.base_material.friction = 0.05;
            create_hull_shape(world, body, &def, &hull.base);
        }
        let kg = weight(players);
        let start = hill.rests[0].middle + Vec3::Z * BIG_R;
        let big = round(world, start, BIG_R, kg, SLICK);
        let gates = (hill.gates.iter())
            .map(|g| {
                let body = still(world, board(g, 0.0));
                let middle = Vec3::new(GAP / 2.0, 0.0, -BOARD_THICK / 2.0);
                let hull =
                    make_offset_box_hull(GAP / 2.0, BOARD_HALF, BOARD_THICK / 2.0, bv(middle));
                create_hull_shape(world, body, &wood(), &hull.base);
                body
            })
            .collect();
        let stops = (hill.rests[1..].iter())
            .map(|r| {
                let body = still(world, posts(r, 0.0));
                for side in STOPS {
                    let c = Capsule {
                        center1: bv(Vec3::new(0.0, side, -0.4)),
                        center2: bv(Vec3::new(0.0, side, 0.7)),
                        radius: PEG_R,
                    };
                    let mut def = wood();
                    def.base_material.friction = 0.2;
                    create_capsule_shape(world, body, &def, &c);
                }
                body
            })
            .collect();
        let logs: Vec<BodyId> = (0..LOGS)
            .map(|i| {
                let at = Vec3::new(-40.0 - 2.0 * i as f32, 0.0, -20.0);
                let body = round(world, at, LOG_R, LOG_KG, 0.6);
                body_disable(world, body);
                body
            })
            .collect();
        Climb {
            hill,
            big,
            kg,
            opened: vec![None; hill.gates.len()],
            gates,
            stops,
            reached: 0,
            since: 0,
            came: vec![None; logs.len()],
            logs,
            sent: 0,
            home: None,
            live: false,
        }
    }

    /// How far down gate `i` is.
    fn down(&self, i: usize, tick: u32) -> f32 {
        self.opened[i].map_or(0.0, |at| (tick - at) as f32 / LOWER as f32)
    }

    /// How far up the posts behind rest `i + 1` are.
    fn up(&self, i: usize, tick: u32) -> f32 {
        match (i + 1).cmp(&self.reached) {
            std::cmp::Ordering::Less => 1.0,
            std::cmp::Ordering::Equal => (tick - self.since) as f32 / RISE as f32,
            std::cmp::Ordering::Greater => 0.0,
        }
    }
}

impl Sim {
    /// `players` marbles behind the big ball at the foot of a hill. Nothing comes down until `go`.
    pub fn climb(hill: &'static Hill, players: usize) -> Sim {
        let mut sim = Sim::along(&hill.course, players);
        for i in 0..sim.players() {
            sim.place(i, hill.start(i, players), Vec3::ZERO);
        }
        sim.climb = Some(Climb::new(&mut sim.world, hill, players));
        sim
    }

    /// The hill being climbed, if one is.
    pub fn hill(&self) -> Option<&'static Hill> {
        self.climb.as_ref().map(|c| c.hill)
    }

    /// The furthest rest the big ball has got to, and whether it is in its cradle.
    pub fn climbed(&self) -> (usize, bool) {
        let c = self.climb.as_ref();
        c.map_or((0, false), |c| (c.reached, c.home.is_some()))
    }

    /// Whether gate `i`'s bridge is down, or on its way.
    pub fn is_open(&self, i: usize) -> bool {
        self.climb.as_ref().is_some_and(|c| c.opened[i].is_some())
    }

    /// Everything that moves on a hill: the big ball, the gates, the posts behind each rest, and
    /// what rolls down (`log_is_out` says which of those are about).
    pub(crate) fn climbing(&self) -> impl Iterator<Item = Pose> + '_ {
        let all = self.climb.iter().flat_map(|c| {
            let big = std::iter::once(&c.big);
            big.chain(&c.gates).chain(&c.stops).chain(&c.logs)
        });
        all.map(|b| self.pose(*b))
    }

    pub(crate) fn log_is_out(&self, i: usize) -> bool {
        let c = self.climb.as_ref();
        c.is_some_and(|c| c.came.get(i).is_some_and(|at| at.is_some()))
    }

    /// Puts the big ball somewhere, at rest: for tests and for looking at one spot.
    pub fn place_big(&mut self, at: Vec3) {
        if let Some(c) = &self.climb {
            let big = c.big;
            self.put(big, at, Vec3::ZERO);
        }
    }

    fn put(&mut self, body: BodyId, at: Vec3, velocity: Vec3) {
        body_set_transform(&mut self.world, body, bv(at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(velocity));
        body_set_angular_velocity(&mut self.world, body, bv(Vec3::ZERO));
    }

    /// The hill's part of a tick.
    pub(crate) fn uphill(&mut self) {
        let Some(mut c) = self.climb.take() else {
            return;
        };
        self.buttons(&mut c);
        let tick = self.tick;
        let mut drive = |body: BodyId, to: Pose| {
            let target = Transform {
                p: bv(to.at),
                q: bq(to.turn),
            };
            body_set_target_transform(&mut self.world, body, target, DT, true);
        };
        for (i, gate) in c.hill.gates.iter().enumerate() {
            drive(c.gates[i], board(gate, c.down(i, tick)));
        }
        for (i, rest) in c.hill.rests[1..].iter().enumerate() {
            drive(c.stops[i], posts(rest, c.up(i, tick)));
        }
        self.weigh(&mut c);
        self.big_ball(&mut c);
        self.roll_down(&mut c);
        self.climb = Some(c);
    }

    /// The ball is as heavy as there are marbles against it to push: whoever is idle, gone or off to a
    /// button leaves it lighter for the rest.
    fn weigh(&mut self, c: &mut Climb) {
        let ball = self.pose(c.big).at;
        let by = |who: &usize| self.marble(*who).at.distance(ball) < BY;
        let kg = weight((0..self.players()).filter(by).count());
        if kg == c.kg {
            return;
        }
        let mut mass = body_get_mass_data(&self.world, c.big);
        let share = kg / c.kg;
        mass.mass *= share;
        for column in [
            &mut mass.inertia.cx,
            &mut mass.inertia.cy,
            &mut mass.inertia.cz,
        ] {
            *column = bv(gv(*column) * share);
        }
        body_set_mass_data(&mut self.world, c.big, mass);
        c.kg = kg;
    }

    /// Someone who hung back until the ball was off without them is beside where it rested last as
    /// soon as they steer again. Until then they are in nobody's way, and in nobody's picture.
    pub(crate) fn bring_up(&mut self, who: usize) {
        let Some(c) = &self.climb else { return };
        let (ball, own) = (self.pose(c.big).at, self.marble(who).at);
        self.marbles[who].state.checkpoint = c.reached;
        // Every climb goes up: below where it rested last is behind it, and above may be ahead.
        let behind = own.z < c.hill.rests[c.reached].middle.z - 0.3;
        if own.distance(ball) > BEHIND && behind && !self.marbles[who].state.falling() {
            self.put_back(who);
        }
    }

    fn buttons(&mut self, c: &mut Climb) {
        for (i, gate) in c.hill.gates.iter().enumerate() {
            if c.opened[i].is_some() {
                continue;
            }
            let on = |who: &usize| {
                let off = self.marble(*who).at - gate.button;
                off.truncate().length() < ON_BUTTON && off.z.abs() < 0.7
            };
            if let Some(who) = (0..self.players()).find(on) {
                c.opened[i] = Some(self.tick);
                self.events.push((who, Event::Opened(gate.button)));
            }
        }
    }

    /// Whether the ball has come to another rest, is lost, or is home.
    fn big_ball(&mut self, c: &mut Climb) {
        let at = self.pose(c.big).at;
        if c.hill.course.fallen(at) {
            // It is walled in all the way: this is only in case.
            let back = c.hill.rests[c.reached].middle + Vec3::Z * (BIG_R + 0.3);
            return self.put(c.big, back, Vec3::ZERO);
        }
        if let Some(next) = c.hill.rests.get(c.reached + 1) {
            let off = at - next.middle;
            let on = off.truncate().dot(next.way);
            // Far enough on for the posts to come up behind it.
            let clear = STOP_IN + PEG_R + BIG_R + 0.05 - REST / 2.0;
            let level = off.z > 0.0 && off.truncate().perp_dot(next.way).abs() < REST / 2.0;
            if on > clear && on < REST / 2.0 && level {
                c.reached += 1;
                c.since = self.tick;
                self.events.push((0, Event::Held(at)));
            }
        }
        // While a bridge is shut the deck before it is a shallow dish: the ball waits in the middle,
        // out of the way of whoever goes for the plank.
        let gate = c.hill.ways_out[c.reached];
        if gate.is_some_and(|g| c.opened[g].is_none()) {
            let off = at.truncate() - c.hill.rests[c.reached].middle.truncate();
            let v = gv(body_get_linear_velocity(&self.world, c.big)).truncate();
            let pull = (off * -DISH - v) * c.kg;
            body_apply_force_to_center(&mut self.world, c.big, bv(pull.extend(0.0)), true);
        }
        let cradle = at.truncate() - c.hill.rests[c.hill.top()].middle.truncate();
        if c.reached == c.hill.top() && cradle.length() < PULLS {
            let v = gv(body_get_linear_velocity(&self.world, c.big)).truncate();
            let pull = (cradle * -30.0 - v * 7.0) * c.kg;
            body_apply_force_to_center(&mut self.world, c.big, bv(pull.extend(0.0)), true);
            if cradle.length() < HOME && c.live && c.home.is_none() {
                c.home = Some(self.tick);
                self.events.push((0, Event::Cradled(at)));
            }
        }
    }

    /// Sends a ball down the climb the big one is on, and takes away what has reached its foot.
    fn roll_down(&mut self, c: &mut Climb) {
        for i in 0..c.logs.len() {
            let Some(came) = c.came[i] else { continue };
            let at = self.pose(c.logs[i]).at;
            let slides = c.hill.slides.iter().flatten();
            let near_foot = |foot: Vec3, head: Vec3| {
                let way = (head - foot).truncate().normalize();
                let off = at - foot;
                off.truncate().dot(way) < 0.3 && off.length() < 6.0
            };
            let done = slides.into_iter().any(|s| near_foot(s.foot, s.head));
            if done || self.tick - came > LASTS || c.hill.course.fallen(at) {
                body_disable(&mut self.world, c.logs[i]);
                c.came[i] = None;
                self.events.push((0, Event::Gone(at)));
            }
        }
        let Some(slide) = c.hill.slides.get(c.reached).copied().flatten() else {
            return;
        };
        let way = (slide.head - slide.foot).truncate().normalize();
        let on = (self.pose(c.big).at - slide.foot).truncate().dot(way);
        // Not until the ball is on its way up, and not on top of it.
        let long = (slide.head - slide.foot).truncate().length();
        let on_it = on > 0.8 && on < long - 3.0;
        if !c.live || !on_it || !self.tick.is_multiple_of(EVERY) {
            return;
        }
        let Some(i) = c.came.iter().position(Option::is_none) else {
            return;
        };
        let aside = [-0.9, 0.5, 1.2, -0.3][c.sent as usize % 4];
        let at = slide.head.truncate() - way * 0.4 + near(way) * aside;
        c.sent += 1;
        c.came[i] = Some(self.tick);
        body_enable(&mut self.world, c.logs[i]);
        let at = at.extend(slide.head.z + LOG_R + 0.05);
        self.put(c.logs[i], at, (way * -1.5).extend(0.0));
        self.events.push((0, Event::Sent(at)));
    }

    pub(crate) fn hash_climb(&self, mut hash: u64) -> u64 {
        let Some(c) = &self.climb else {
            return hash;
        };
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        add(c.reached as u32);
        add(c.since);
        add(c.kg.to_bits());
        add(c.sent);
        add(u32::from(c.live));
        add(c.home.map_or(0, |at| at + 1));
        for at in c.opened.iter().chain(&c.came) {
            add(at.map_or(0, |at| at + 1));
        }
        hash
    }
}
