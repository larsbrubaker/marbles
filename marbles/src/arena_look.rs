//! The Knockout arena drawn: maple hexagons on painted blocks, floating on one fat post. A tile
//! about to go turns red and shakes, then tumbles away; when is `arena`'s to say. The camera
//! takes in the whole floor and comes closer as it shrinks, so everyone shares one picture.

use gfg_scene::{srgb, Camera};
use gfg_toy::mesh::At;
use gfg_toy::{ease, Ball, Material, Mesh, MeshId, Overlay, Part, Toy, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::arena::{self, Tile, THICK, TOP, WARNING};
use crate::course::MARBLE_R;
use crate::course_look::turned_peg;
use crate::gremlin::{SLICK, WOUND};
use crate::look::{self, paint, wood, FLOOR, FOV, FROM, RED, TEAL, YELLOW};
use crate::power_look::PowerSet;
use crate::run::{Session, Spark, Stage, HZ, SPARK};
use crate::signs::{Signs, CREAM, GOLD};
use crate::sim::{Pose, Sim};
use crate::windup_look;

/// How much of a tile's thickness is its maple top.
const LID: f32 = 0.17;
/// Seconds a tile takes to fall out of sight.
const TUMBLE: f32 = 1.3;

pub struct ArenaSet {
    /// By wood and by paint.
    tiles: [[MeshId; 3]; 2],
    middle: MeshId,
    going: MeshId,
    post: MeshId,
    stand: MeshId,
    gremlin: MeshId,
    eyes: MeshId,
    grease: MeshId,
    crab: MeshId,
    key: MeshId,
    powers: PowerSet,
}

fn tile(lid: (Material, Vec3), block: (Material, Vec3)) -> Mesh {
    let mut m = Mesh::new();
    let outline = |share: f32| arena::corners().map(|c| c * share);
    m.cut(
        At::flat(-Vec3::Z * LID / 2.0),
        &outline(0.985),
        LID,
        0.035,
        lid,
    );
    let high = THICK - LID;
    let at = -Vec3::Z * (LID + high / 2.0 - 0.01);
    m.cut(At::flat(at), &outline(0.93), high, 0.04, block);
    m
}

impl ArenaSet {
    pub fn new(renderer: &mut ToyRenderer) -> ArenaSet {
        let paints = [RED, TEAL, YELLOW];
        let maple = |c: u32| (Material::Wood, srgb(c));
        let mut stand = Mesh::new();
        let tall = TOP - THICK - FLOOR;
        let foot = Vec3::Z * FLOOR;
        // Stacked blocks, each its own width and colour, under the middle.
        let blocks = [
            (1.5, 0.16, TEAL),
            (0.95, 0.30, YELLOW),
            (0.7, 0.36, RED),
            (1.0, 0.18, TEAL),
        ];
        let mut z = 0.0;
        for (r, share, c) in blocks {
            let high = share * tall;
            let e = 0.09;
            let p = [
                (0.0, 0.0),
                (r - e, 0.0),
                (r, e),
                (r, high - e),
                (r - e, high),
                (0.0, high),
            ];
            stand.turned(foot + Vec3::Z * z, &p.map(Vec2::from), paint(c));
            z += high;
        }
        let mut post = Mesh::new();
        turned_peg(&mut post, Vec3::ZERO, TEAL);
        ArenaSet {
            tiles: [0xE8B68C, 0xD79C6B]
                .map(|w| paints.map(|c| renderer.add(tile(maple(w), paint(c))))),
            middle: renderer.add(tile(paint(YELLOW), wood())),
            going: renderer.add(tile(paint(RED), paint(RED))),
            post: renderer.add(post),
            stand: renderer.add(stand),
            gremlin: renderer.add(gremlin()),
            eyes: renderer.add(eyes()),
            grease: renderer.add(grease()),
            crab: renderer.add(windup_look::crab_mesh()),
            key: renderer.add(windup_look::key_mesh()),
            powers: PowerSet::new(renderer),
        }
    }

    pub fn meshes(&self) -> Vec<MeshId> {
        let own = [
            self.middle,
            self.going,
            self.post,
            self.stand,
            self.gremlin,
            self.eyes,
            self.grease,
            self.crab,
            self.key,
        ];
        own.into_iter()
            .chain(self.tiles.into_iter().flatten())
            .chain(self.powers.meshes())
            .collect()
    }

    fn of(&self, t: Tile) -> MeshId {
        if t.ring() == 0 {
            return self.middle;
        }
        // Three colours of block and two of maple, so no two neighbours are quite alike.
        let paint = (t.q - t.r).rem_euclid(3) as usize;
        let wood = usize::from((t.q + 2 * t.r).rem_euclid(3) == 0);
        self.tiles[wood][paint]
    }

    /// The puddles, and the gremlins of people who are out, each over the ring where its trick
    /// would land. The ring fills out as it rests.
    fn mischief(&self, session: &Session, ring: MeshId, out: &mut Vec<Part>) {
        for (patch, age) in session.sim.patches() {
            let left = (SLICK - age) as f32 / HZ as f32;
            let size = ease::pop(age as f32 / 14.0) * ease::smooth(left / 0.6);
            // It goes with its tile, and leaves the edge to show when that is about to.
            let on = patch.tiles.iter().flatten();
            for tile in on.filter(|t| size > 0.02 && session.sim.tile_left(**t) > 0) {
                let at = tile.middle().extend(TOP + 0.012);
                let size = Vec3::new(size, size, 1.0);
                let place = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, at);
                out.push(Part::new(self.grease, place));
            }
        }
        for (crab, age) in session.sim.crabs() {
            let left = (WOUND - age.min(WOUND)) as f32 / HZ as f32;
            let size = ease::pop(age as f32 / 14.0) * ease::smooth(left / 0.4);
            if size < 0.02 {
                continue;
            }
            let pose = crab.toy.pose(age, None);
            let stood = Mat4::from_rotation_translation(pose.turn, pose.at)
                * Mat4::from_scale(Vec3::splat(size));
            out.push(Part::new(self.crab, stood));
            let own = Pose {
                at: Vec3::ZERO,
                turn: Quat::IDENTITY,
            };
            if let Some(key) = windup_look::key(&crab.toy, &own, session.seconds) {
                out.push(Part::new(self.key, stood * key));
            }
        }
        for (i, seat) in session.seats.iter().enumerate() {
            let (Some(g), Some(at)) = (session.sim.gremlin(i), session.sim.gremlin_at(i)) else {
                continue;
            };
            if seat.bot || session.stage != Stage::Play {
                continue;
            }
            let own = look::color(seat.color);
            let ready = g.is_ready();
            let bob = 0.08 * (session.seconds * 3.1 + i as f32).sin();
            let spot = |size: f32, up: f32| {
                let at = at + Vec3::Z * up;
                Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::IDENTITY, at)
            };
            let wide = 0.2 + 0.25 * session.wound(i);
            let mut mark = Part::new(ring, spot(wide, 0.05));
            mark.tint = own;
            mark.glow = if ready { 0.5 } else { 0.0 };
            out.push(mark);
            let big = if ready { 0.78 } else { 0.62 };
            let mut imp = Part::new(self.gremlin, spot(big, 1.05 + bob));
            imp.tint = own;
            imp.glow = if ready { 0.25 } else { 0.0 };
            out.extend([imp, Part::new(self.eyes, spot(big, 1.05 + bob))]);
        }
    }

    fn parts(&self, sim: &Sim) -> Vec<Part> {
        let mut out = vec![Part::new(self.stand, Mat4::IDENTITY)];
        let tick = sim.state(0).tick as f32;
        for t in arena::tiles() {
            let left = sim.tile_left(t);
            let odd = (t.q * 7 + t.r * 13) as f32;
            let mut at = t.middle().extend(TOP);
            let mut turn = Quat::IDENTITY;
            if left <= 0 {
                let age = left.unsigned_abs() as f32 / HZ as f32;
                if age > TUMBLE {
                    continue;
                }
                at.z -= 7.0 * age * age;
                let axis = Vec3::new(odd.sin(), odd.cos(), 0.0);
                turn = Quat::from_axis_angle(axis, age * 2.4);
            } else if left < WARNING as i32 {
                // It shakes harder as its time comes.
                let near = 1.0 - left as f32 / WARNING as f32;
                at.x += (tick * 1.9 + odd).sin() * 0.03 * near;
                at.y += (tick * 2.3 + odd).cos() * 0.03 * near;
                at.z -= 0.05 * ease::smooth(near * 3.0);
            }
            let place = Mat4::from_rotation_translation(turn, at);
            let warned = left < WARNING as i32;
            let mut part = Part::new(if warned { self.going } else { self.of(t) }, place);
            if warned && left > 0 {
                part.glow = 0.12 + 0.12 * (tick * 0.35).sin();
            }
            out.push(part);
            if arena::posts().any(|p| p == t) {
                out.push(Part::new(self.post, place));
            }
        }
        out
    }
}

/// A round imp with two horns, a unit across, its colour the player's: only its tint.
fn gremlin() -> Mesh {
    let white = (Material::Lacquer, Vec3::ONE);
    let mut m = Mesh::new();
    m.ball(Vec3::ZERO, 0.5, white);
    let side = look::to_world(Vec2::X).extend(0.0);
    for s in [-1.0f32, 1.0] {
        let foot = side * s * 0.27 + Vec3::Z * 0.36;
        let lean = Quat::from_rotation_arc(Vec3::Z, (Vec3::Z + side * s * 0.7).normalize());
        let horn = [(0.15, 0.0), (0.11, 0.18), (0.05, 0.34), (0.0, 0.42)];
        m.turned(At::new(foot, lean), &horn.map(Vec2::from), white);
    }
    m
}

/// Its eyes, which look at the camera and keep their own colours.
fn eyes() -> Mesh {
    let mut m = Mesh::new();
    let side = look::to_world(Vec2::X).extend(0.0);
    let front = FROM.normalize();
    for s in [-1.0f32, 1.0] {
        let way = (front + side * s * 0.42).normalize();
        m.ball(way * 0.42, 0.15, (Material::Lacquer, Vec3::ONE));
        m.ball(way * 0.51, 0.085, (Material::Lacquer, srgb(0x1A1020)));
    }
    m
}

/// Grease on one tile: its shape, softened, a little inside its edge.
fn grease() -> Mesh {
    let edge: Vec<Vec2> = (0..40)
        .map(|i| {
            let a = i as f32 / 40.0 * std::f32::consts::TAU;
            let r = arena::TILE * (0.80 - 0.045 * (6.0 * a).cos());
            Vec2::from_angle(a) * r
        })
        .collect();
    let mut m = Mesh::new();
    let look = (Material::Lacquer, srgb(0x4A1D5E));
    m.cut(At::flat(Vec3::ZERO), &edge, 0.05, 0.02, look);
    m
}

/// Little stars thrown up where two marbles met, more and faster the harder they did.
pub(crate) fn burst(parts: &mut Vec<Part>, star: MeshId, spark: &Spark) {
    let hard = (spark.speed / 8.0).min(1.0);
    let many = 6 + (10.0 * hard) as usize;
    let t = spark.age;
    for i in 0..many {
        let n = i as f32;
        let odd = |k: f32| (n * 2.399 + k * 1.7 + spark.at.x * 5.0).sin();
        let around = Vec2::from_angle(n / many as f32 * std::f32::consts::TAU + odd(0.0) * 0.4);
        let out = around * (1.6 + 2.6 * hard) * (0.7 + 0.3 * odd(1.0)) * t;
        let up = 0.25 + (3.0 + 1.5 * odd(2.0)) * t - 6.0 * t * t;
        let size = (0.22 + 0.22 * hard) * (1.0 - ease::smooth(t / SPARK)) * ease::pop(t / 0.08);
        let turn = Quat::from_euler(glam::EulerRot::XYZ, 0.9 + t * 6.0 * odd(3.0), t * 7.0, n);
        let at = spark.at + out.extend(up);
        let place = Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, at);
        let mut part = Part::new(star, place);
        part.tint = srgb([GOLD, CREAM, YELLOW][i % 3]);
        part.glow = 0.8 * (1.0 - t / SPARK);
        parts.push(part);
    }
}

/// The burning fuse on whoever has it: a ring that beats and sparks that spit from the top. It
/// beats no faster to look at, for how long it has is only to be heard.
fn flame(session: &Session, signs: &Signs, parts: &mut Vec<Part>) {
    let Some(lit) = session
        .sim
        .lit()
        .filter(|l| !session.sim.state(l.who).falling())
    else {
        return;
    };
    let at = session.marble(lit.who).at;
    let beat = 0.5 + 0.5 * (session.seconds * 9.0).sin();
    let size = Vec3::splat(0.52 + 0.08 * beat);
    let foot = at.with_z(at.z - MARBLE_R + 0.03);
    let place = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, foot);
    let mut mark = Part::new(signs.hoop, place);
    mark.tint = srgb(RED);
    mark.glow = 0.5 + 0.5 * beat;
    parts.push(mark);
    for i in 0..9 {
        let n = i as f32;
        let t = (session.seconds * 2.6 + n / 9.0).fract();
        let round = Vec2::from_angle(n * 2.4 + (session.seconds * 2.6 + n / 9.0).floor() * 1.3);
        let out = round * 0.55 * t;
        let up = MARBLE_R + 0.05 + 1.5 * t - 1.3 * t * t;
        let turn = Quat::from_euler(glam::EulerRot::XYZ, 0.9 + t * 5.0, t * 6.0, n);
        let size = Vec3::splat(0.24 * (1.0 - t * t));
        let at = at + out.extend(up);
        let mut part = Part::new(
            signs.star,
            Mat4::from_scale_rotation_translation(size, turn, at),
        );
        part.tint = srgb([GOLD, RED, YELLOW][i % 3]);
        part.glow = 0.9;
        parts.push(part);
    }
}

/// How far the floor reaches now, for the camera: it closes in slowly after each ring goes.
fn reach(session: &Session) -> f32 {
    let sim = &session.sim;
    // Each ring's share of the floor, let go over the seconds after its tiles have.
    let far = |t: Tile| t.middle().length();
    let whole = arena::tiles().map(far).fold(0.0, f32::max);
    let mut out = whole;
    for ring in (1..=arena::RINGS).rev() {
        let of = |r: i32| {
            let ring = arena::tiles().filter(move |t| t.ring() == r);
            ring.map(far).fold(0.0, f32::max)
        };
        let last = (arena::tiles().filter(|t| t.ring() == ring))
            .map(|t| sim.tile_left(t))
            .max()
            .unwrap_or(i32::MAX);
        let gone = ease::smooth(-(last as f32) / (2.0 * HZ as f32));
        out -= (of(ring) - of(ring - 1)) * gone;
    }
    // Never so close that a marble shoved off leaves the picture at once.
    // And the winner stands small behind the result.
    let least = if session.stage == Stage::Done {
        7.0
    } else {
        2.6
    };
    out.max(least) + arena::TILE
}

/// Everyone on one picture of `size` pixels, lit to `dim` of full; the floor's middle is moved
/// `aside` on the screen, in shares of its own reach.
pub fn toy(session: &Session, set: &look::Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    let aspect = size.x / size.y.max(1.0);
    let half = (FOV / 2.0).to_radians().tan();
    let reach = reach(session);
    // Its breadth fills the width or its foreshortened depth the height, whichever is tighter;
    // the scores have the top.
    let room = 1.0 + aside.abs().max_element();
    let distance = (reach * 1.12 * room / (half * aspect)).max(reach * 0.88 / half);
    let up = look::to_world(Vec2::Y).extend(0.0);
    let right = look::to_world(Vec2::X).extend(0.0);
    // A gremlin's bell shakes it, less and less.
    let t = session.seconds;
    let rung = (right * (t * 43.0).sin() + up * (t * 37.0).cos()) * 0.16 * session.rung;
    let middle = (up * (aside.y + 0.06) + right * aside.x) * reach;
    let target = Vec3::Z * (TOP - 0.2) + middle + rung;
    let camera = session.eye.unwrap_or(Camera {
        eye: target + FROM.normalize() * distance,
        target,
        fov_y: FOV.to_radians(),
        near: 1.0,
        far: distance + 60.0,
    });
    let mut parts = Vec::new();
    if let Some(arena) = set.arena() {
        parts = arena.parts(&session.sim);
        arena.mischief(session, set.signs.hoop, &mut parts);
        arena.powers.token(session, set.signs.hoop, &mut parts);
    }
    flame(session, &set.signs, &mut parts);
    for spark in &session.sparks {
        burst(&mut parts, set.signs.star, spark);
    }
    let balls: Vec<Ball> = (0..session.seats.len())
        .filter(|i| !session.sim.state(*i).gone())
        .filter_map(|i| match set.arena() {
            Some(a) => {
                let ball = a.powers.marble(session, i, set.signs.hoop, &mut parts);
                ball.map(|mut b| {
                    if session.sim.is_lit(i) {
                        b.color = b.color.lerp(srgb(RED), 0.35);
                        b.glow = 0.6 + 0.3 * (session.seconds * 9.0).sin();
                    }
                    b
                })
            }
            None => Some(look::ball(session, i)),
        })
        .collect();
    Toy {
        camera,
        parts,
        balls,
        focus: Vec3::Z * TOP,
        reach: 13.0,
        overlay: None::<Overlay>,
        ..look::light(dim)
    }
}
