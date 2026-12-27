//! The picture of a game: a toy-box course of maple, lacquered blocks and brass over a coral
//! floor, with glass marbles (gfg-toy draws it). `build` makes the course's meshes once; `toy`
//! is one player's view of a frame. The camera never turns: it looks from one corner, so a
//! direction on the screen is always the same direction on the course.

use agg_gui::text::Font;
use gfg_scene::{srgb, Camera};
use gfg_toy::mesh::{frame, At};
use gfg_toy::{Ball, Material, Mesh, MeshId, Part, Toy, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::arena_look::{self, ArenaSet};
use crate::course::{self, Kind, Road, MARBLE_R};
use crate::hud;
use crate::pad::Pad;
use crate::run::{Mode, Session};
use crate::signs::{self, Signs};

/// From what the camera looks at toward its eye.
pub(crate) const FROM: Vec3 = Vec3::new(-1.0, -1.0, 1.15);
const DISTANCE: f32 = 12.5;
pub(crate) const FOV: f32 = 32.0;
/// At least this much of the course either side of the marble, metres, on an upright phone too.
const HALF_WIDTH: f32 = 3.6;
/// The coral floor, below anywhere a marble falls before it is put back.
pub(crate) const FLOOR: f32 = -3.0;

/// The players' colours, sRGB: the order seats are taken in.
pub const COLORS: [u32; 8] = [
    0x12C9C4, 0xF2453D, 0xFFC21A, 0x8B45E0, 0x35B544, 0xFF7A1A, 0xF05FA8, 0x2F6BEA,
];

pub fn color(who: usize) -> Vec3 {
    srgb(COLORS[who % COLORS.len()])
}

/// A push on the screen (x right, y up) as one on the course.
pub fn to_world(push: Vec2) -> Vec2 {
    let up = -FROM.truncate().normalize();
    Vec2::new(up.y, -up.x) * push.x + up * push.y
}

/// How much further off the whole course is seen from.
const OVERVIEW: f32 = 1.9;

fn camera(focus: Vec3, aspect: f32) -> Camera {
    let fov_y = FOV.to_radians();
    let distance = DISTANCE.max(HALF_WIDTH / ((fov_y / 2.0).tan() * aspect.max(0.1)));
    Camera {
        eye: focus + FROM.normalize() * distance,
        target: focus,
        fov_y,
        near: 1.0,
        far: distance + 60.0,
    }
}

const MAPLE: u32 = 0xE8B68C;
pub(crate) const RED: u32 = 0xD9302B;
pub(crate) const YELLOW: u32 = 0xF7B512;
pub(crate) const TEAL: u32 = 0x118C86;
const BRASS: u32 = 0xDDAE58;
const ROPE: u32 = 0xD9B27C;
const CORAL: u32 = 0xF4574B;

pub(crate) fn wood() -> (Material, Vec3) {
    (Material::Wood, srgb(MAPLE))
}

pub(crate) fn paint(c: u32) -> (Material, Vec3) {
    (Material::Lacquer, srgb(c))
}

fn brass() -> (Material, Vec3) {
    (Material::Metal, srgb(BRASS))
}

/// The course's meshes.
pub struct Set {
    course: MeshId,
    hammer: MeshId,
    gear: MeshId,
    pub signs: Signs,
    pub pad: Pad,
    pub arena: ArenaSet,
}

/// Makes everything and gives it to `renderer`.
pub fn build(renderer: &mut ToyRenderer, font: &Font) -> Set {
    Set {
        signs: Signs::new(renderer, font),
        pad: Pad::new(renderer),
        arena: ArenaSet::new(renderer),
        course: renderer.add(course_mesh()),
        hammer: renderer.add(hammer_mesh()),
        gear: renderer.add(gear_mesh()),
    }
}

fn course_mesh() -> Mesh {
    let mut m = Mesh::new();
    let roads = course::roads();
    for (n, r) in roads.iter().enumerate() {
        match r.kind {
            Kind::Bridge => {}
            Kind::Plank => plank(&mut m, r),
            _ => road(&mut m, r, n),
        }
    }
    legs(&mut m, &roads);
    rails(&mut m);
    for (i, peg) in course::pegs().iter().enumerate() {
        turned_peg(&mut m, *peg, [RED, TEAL][i % 2]);
    }
    gallows(&mut m);
    bridge(&mut m);
    arch(&mut m);
    gear_stand(&mut m);
    m
}

const TOP: f32 = 0.16;

/// A road: a boarded maple top over a row of painted blocks.
fn road(m: &mut Mesh, r: &Road, n: usize) {
    let along = r.b - r.a;
    let turn = frame(along);
    let up = turn * Vec3::Z;
    let long = along.length();
    let middle = (r.a + r.b) / 2.0;
    let at = At::new(middle - up * (TOP / 2.0), turn);
    let first = m.vertices.len();
    m.rounded_box(
        at,
        Vec3::new(long + 0.004, r.width, TOP),
        0.045,
        (Material::Boards, srgb(MAPLE)),
    );
    // Its boards start where no other road's do.
    for v in &mut m.vertices[first..] {
        v.grain[0] += 3.7 * n as f32;
        v.grain[1] += 1.13 * n as f32;
    }
    // Blocks round the edge, inset, each its own colour, with maple between now and then.
    let high = 0.52;
    let sides = [(Vec3::X, long, r.width), (Vec3::Y, r.width, long)];
    for (axis, (way, run, over)) in sides.into_iter().enumerate() {
        let count = (run / 1.9).round().max(1.0) as usize;
        let piece = run / count as f32;
        let across = if axis == 0 { Vec3::Y } else { Vec3::X };
        for side in [-1.0f32, 1.0] {
            for i in 0..count {
                let c = -run / 2.0 + piece * (i as f32 + 0.5);
                let local = way * c + across * side * (over / 2.0 - 0.15)
                    - Vec3::Z * (TOP + high / 2.0 - 0.01);
                let size = way * (piece - 0.012) + across * 0.26 + Vec3::Z * high;
                let pick = (i + n * 2 + axis + usize::from(side > 0.0) * 2) % 5;
                let look = match pick {
                    0 => paint(RED),
                    1 => paint(TEAL),
                    2 => paint(YELLOW),
                    3 => paint(RED),
                    _ => wood(),
                };
                m.rounded_box(At::new(middle + turn * local, turn), size, 0.035, look);
            }
        }
    }
    // Just under the top and as long as it, so where two roads meet there is a shallow groove
    // and not a slot.
    let lining = Vec3::new(long + 0.01, r.width - 0.1, 0.12);
    m.rounded_box(
        At::new(middle - up * (0.03 + 0.06), turn),
        lining,
        0.002,
        wood(),
    );
    // The middle is filled, so the sun does not shine up between the blocks.
    let core = Vec3::new(long - 0.4, r.width - 0.4, high - 0.1);
    let under = middle - up * (TOP + high / 2.0);
    m.rounded_box(At::new(under, turn), core, 0.02, wood());
}

/// The narrow way: one long beam, painted yellow so the risk is plain, with a maple tread.
fn plank(m: &mut Mesh, r: &Road) {
    let along = r.b - r.a;
    let turn = frame(along);
    let up = turn * Vec3::Z;
    let long = along.length();
    let middle = (r.a + r.b) / 2.0;
    let tread = Vec3::new(long + 0.02, r.width, 0.12);
    m.rounded_box(At::new(middle - up * 0.06, turn), tread, 0.04, wood());
    let beam = Vec3::new(long + 0.02, r.width - 0.14, 0.2);
    m.rounded_box(At::new(middle - up * 0.21, turn), beam, 0.04, paint(YELLOW));
}

/// Maple columns with painted bands, standing on the floor.
fn legs(m: &mut Mesh, roads: &[Road]) {
    let mut n = 0;
    for r in roads.iter().filter(|r| r.kind == Kind::Deck) {
        let middle = (r.a + r.b) / 2.0;
        let long = r.a.distance(r.b);
        let spots: Vec<Vec3> = if long > 4.5 && r.width > 3.0 {
            vec![
                middle + Vec3::new(long * 0.32, r.width * 0.26, 0.0),
                middle + Vec3::new(-long * 0.32, -r.width * 0.26, 0.0),
            ]
        } else {
            vec![middle]
        };
        for at in spots {
            let top = at.z - 0.6;
            let foot = Vec3::new(at.x, at.y, FLOOR);
            let tall = top - FLOOR;
            let thick = 0.52;
            let post = [(thick, 0.0), (thick, tall)].map(Vec2::from);
            m.turned(foot, &post, wood());
            let mut band = |z: f32, high: f32, out: f32, c: u32| {
                let (r, e) = (thick + out, 0.05);
                let p = [
                    (thick * 0.9, 0.0),
                    (r - e, 0.0),
                    (r - e * 0.3, e * 0.3),
                    (r, e),
                    (r, high - e),
                    (r - e * 0.3, high - e * 0.3),
                    (r - e, high),
                    (thick * 0.9, high),
                ];
                m.turned(foot + Vec3::Z * z, &p.map(Vec2::from), paint(c));
            };
            let c = [YELLOW, TEAL, RED];
            band(tall - 0.5, 0.5, 0.22, c[n % 3]);
            band(tall - 1.6, 0.34, 0.10, c[(n + 1) % 3]);
            band(0.0, 0.5, 0.2, c[(n + 2) % 3]);
            n += 1;
        }
    }
}

/// Brass bars on brass posts. Rails that meet are one bar bent round the corner.
fn rails(m: &mut Mesh) {
    let all = course::rails();
    let up = Vec3::Z * (course::RAIL_HIGH - 0.06);
    let mut i = 0;
    while i < all.len() {
        let mut line = vec![all[i].a, all[i].b];
        while i + 1 < all.len() && all[i + 1].a.distance(all[i].b) < 0.01 {
            i += 1;
            line.push(all[i].b);
        }
        i += 1;
        let last = line.len() - 1;
        let mut bar: Vec<Vec3> = line.iter().map(|p| *p + up).collect();
        // Each end turns down into the road.
        let toward = |a: Vec3, b: Vec3| (b - a).normalize_or_zero() * 0.02;
        bar.insert(0, line[0] - Vec3::Z * 0.05 + toward(line[0], line[1]));
        bar.push(line[last] - Vec3::Z * 0.05 + toward(line[last], line[last - 1]));
        m.tube(&bar, 0.062, 0.26, brass());
        for w in line.windows(2) {
            let posts = (w[0].distance(w[1]) / 1.7).round().max(1.0) as u32;
            for k in 1..posts {
                let at = w[0].lerp(w[1], k as f32 / posts as f32);
                m.tube(&[at - Vec3::Z * 0.05, at + up], 0.042, 0.0, brass());
                foot(m, at);
            }
        }
        foot(m, line[0]);
        foot(m, line[last]);
        for corner in &line[1..last] {
            // A post a little before each bend, where the bar is straight again.
            let _ = corner;
        }
    }
}

/// The collar a post stands in.
fn foot(m: &mut Mesh, at: Vec3) {
    let p = [(0.115, -0.03), (0.115, 0.03), (0.10, 0.05), (0.055, 0.055)];
    m.turned(at, &p.map(Vec2::from), brass());
}

/// A maple peg with a painted, rounded cap.
pub(crate) fn turned_peg(m: &mut Mesh, at: Vec3, cap: u32) {
    let r = course::PEG_R;
    let high = course::PEG_HIGH + 0.18;
    let post = [(r, -0.12), (r, high - 0.22)].map(Vec2::from);
    m.turned(at, &post, wood());
    let mut p: Vec<Vec2> = vec![
        Vec2::new(r * 0.9, high - 0.24),
        Vec2::new(r + 0.02, high - 0.24),
    ];
    for i in 0..=6 {
        let a = i as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
        let e = 0.11;
        p.push(Vec2::new(
            r + 0.02 - e + e * a.cos(),
            high + 0.02 + e * a.sin(),
        ));
    }
    p.push(Vec2::new(0.0, high + 0.02 + 0.13));
    m.turned(at, &p, paint(cap));
}

/// What the hammer hangs from: one painted post on the far side, since a second would stand where
/// the plank ends, with a brass axle.
fn gallows(m: &mut Mesh) {
    let axle = course::HAMMER_AXLE;
    let post = axle + Vec3::Y * 2.35;
    let foot = post - Vec3::Z * 4.4;
    m.rounded_box(
        (foot + post) / 2.0 + Vec3::Z * 0.2,
        Vec3::new(0.5, 0.42, 4.9),
        0.07,
        paint(TEAL),
    );
    m.rounded_box(
        foot + Vec3::Z * 1.4,
        Vec3::new(0.8, 0.56, 0.36),
        0.06,
        paint(YELLOW),
    );
    m.tube(
        &[axle - Vec3::Y * 0.42, post + Vec3::Y * 0.36],
        0.11,
        0.0,
        brass(),
    );
    m.ball(post + Vec3::Y * 0.36, 0.17, brass());
    let brace = [post - Vec3::Z * 0.95, post - Vec3::Y * 0.95 + Vec3::Z * 0.0];
    m.tube(&brace, 0.07, 0.0, brass());
}

/// The hammer about its axle: a brass arm and a red drum with maple faces.
fn hammer_mesh() -> Mesh {
    let mut m = Mesh::new();
    let low = -Vec3::Z * course::HAMMER_ARM;
    m.tube(&[Vec3::ZERO, low], 0.085, 0.0, brass());
    let ring = [(0.0, -0.17), (0.2, -0.17), (0.2, 0.17), (0.0, 0.17)].map(Vec2::from);
    m.turned(
        At::new(Vec3::ZERO, Quat::from_rotation_x(1.5707964)),
        &ring,
        paint(YELLOW),
    );
    let (r, half) = (
        course::HAMMER_R,
        course::HAMMER_HALF + course::HAMMER_R * 0.62,
    );
    let along = At::new(low, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    let drum: Vec<Vec2> = [
        (0.0, -half),
        (r * 0.55, -half),
        (r * 0.80, -half + 0.05),
        (r * 0.95, -half + 0.17),
        (r, -half + 0.32),
        (r, half - 0.32),
        (r * 0.95, half - 0.17),
        (r * 0.80, half - 0.05),
        (r * 0.55, half),
        (0.0, half),
    ]
    .map(Vec2::from)
    .to_vec();
    m.turned(along, &drum, paint(RED));
    for x in [-1.0f32, 1.0] {
        let hoop = [
            (r * 0.98, -0.05),
            (r + 0.03, -0.04),
            (r + 0.03, 0.04),
            (r * 0.98, 0.05),
        ];
        let at = At::new(low + Vec3::X * x * (half - 0.36), along.turn);
        m.turned(at, &hoop.map(Vec2::from), brass());
    }
    m
}

/// Where the big gear turns, over the open middle of the course, on a stand of its own.
const GEAR: Vec3 = Vec3::new(5.6, 6.6, 3.4);

fn gear_stand(m: &mut Mesh) {
    for y in [-0.62f32, 0.62] {
        let at = GEAR + Vec3::Y * y;
        let foot = Vec3::new(at.x, at.y, FLOOR);
        let tall = GEAR.z - FLOOR;
        m.rounded_box(
            (at + foot) / 2.0,
            Vec3::new(0.62, 0.34, tall),
            0.07,
            paint(RED),
        );
        m.band(
            at,
            0.0001,
            (0.0, std::f32::consts::PI),
            Vec2::new(0.62, 0.34),
            paint(RED),
        );
        m.rounded_box(
            foot + Vec3::Z * 0.3,
            Vec3::new(1.2, 0.5, 0.6),
            0.07,
            paint(TEAL),
        );
    }
    m.tube(
        &[GEAR - Vec3::Y * 0.95, GEAR + Vec3::Y * 0.95],
        0.17,
        0.0,
        brass(),
    );
}

fn gear_mesh() -> Mesh {
    let mut m = Mesh::new();
    let face = At::new(
        Vec3::ZERO,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    m.gear(face, 1.45, 9, 0.42, paint(YELLOW));
    let hub = [
        (0.0, -0.36),
        (0.30, -0.36),
        (0.36, -0.30),
        (0.36, 0.30),
        (0.30, 0.36),
        (0.0, 0.36),
    ];
    m.turned(face, &hub.map(Vec2::from), brass());
    m
}

/// Planks on ropes between four red posts with brass balls.
fn bridge(m: &mut Mesh) {
    const PLANKS: u32 = 15;
    let half = course::BRIDGE_WIDE / 2.0;
    for i in 0..PLANKS {
        let (a, b) = (
            course::bridge(i as f32 / PLANKS as f32),
            course::bridge((i + 1) as f32 / PLANKS as f32),
        );
        let turn = frame(b - a);
        let at = (a + b) / 2.0 - turn * Vec3::Z * 0.06;
        // Its grain runs across the bridge.
        let turn = turn * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let size = Vec3::new(course::BRIDGE_WIDE + 0.1, a.distance(b) - 0.045, 0.12);
        m.rounded_box(At::new(at, turn), size, 0.035, wood());
    }
    let rope = (Material::Rope, srgb(ROPE));
    for side in [-1.0f32, 1.0] {
        let over =
            |t: f32, high: f32| course::bridge(t) + Vec3::new(side * (half + 0.06), 0.0, high);
        for end in [0.0, 1.0] {
            let at = over(end, 0.0);
            let post = [
                (0.15, -0.5),
                (0.15, 0.78),
                (0.19, 0.80),
                (0.19, 0.88),
                (0.0, 0.9),
            ];
            m.turned(at, &post.map(Vec2::from), paint(RED));
            m.ball(at + Vec3::Z * 1.02, 0.17, brass());
        }
        let line: Vec<Vec3> = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                over(t, 0.68 - 0.5 * t * (1.0 - t))
            })
            .collect();
        m.tube(&line, 0.05, 0.0, rope);
        for i in 1..12 {
            let t = i as f32 / 12.0;
            let top = over(t, 0.68 - 0.5 * t * (1.0 - t));
            m.tube(&[over(t, -0.08), top], 0.028, 0.0, rope);
        }
        let low: Vec<Vec3> = (0..=16).map(|i| over(i as f32 / 16.0, -0.08)).collect();
        m.tube(&low, 0.042, 0.0, rope);
    }
}

/// The finish: a fat yellow arch on red feet.
fn arch(m: &mut Mesh) {
    let ring = course::RING;
    let deck = 2.0;
    let r = course::RING_R + 0.28;
    let spring = deck + 0.62;
    let thick = Vec2::new(0.5, 0.62);
    let at = Vec3::new(ring.x, ring.y, spring);
    // Alternating blocks round the bend.
    let blocks = 7;
    for i in 0..blocks {
        let span = std::f32::consts::PI / blocks as f32;
        let (a, b) = (i as f32 * span + 0.006, (i + 1) as f32 * span - 0.006);
        let c = [YELLOW, RED, YELLOW, TEAL][i % 4];
        m.band(at, r, (a, b), thick, paint(c));
    }
    for x in [-r, r] {
        let foot = Vec3::new(ring.x + x, ring.y, deck + 0.31);
        m.rounded_box(foot, Vec3::new(0.62, 0.74, 0.62), 0.06, paint(TEAL));
    }
}

/// A frame of `session` as player `who` sees it on `size` pixels; `alone` when the whole screen
/// is theirs.
pub fn toy(session: &Session, set: &Set, who: usize, size: Vec2, alone: bool) -> Toy {
    let dim = 1.0 - hud::dim(session) * f32::from(alone);
    let mut toy = match session.mode {
        Mode::Race => scene(session, set, session.seats[who].focus, size, dim),
        Mode::Knockout => arena_look::toy(session, set, size, Vec2::ZERO, dim),
    };
    toy.overlay =
        (session.eye.is_none()).then(|| signs::over(session, &set.signs, who, size, alone));
    toy
}

/// The whole course at once, and everyone on it: for a part of a split screen nobody plays in.
pub fn overview(session: &Session, set: &Set, size: Vec2) -> Toy {
    let ends = course::checkpoints();
    let (low, high) = ends
        .iter()
        .map(|c| c.at)
        .chain([course::RING])
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
    let middle = (low + high) / 2.0;
    let mut toy = scene(session, set, middle, size, 1.0);
    let c = &mut toy.camera;
    c.eye = middle + (c.eye - middle) * OVERVIEW;
    c.far *= OVERVIEW;
    toy.reach = 26.0;
    toy
}

/// The course and everyone on it, looking at `focus`, lit to `dim` of full.
pub fn scene(session: &Session, set: &Set, focus: Vec3, size: Vec2, dim: f32) -> Toy {
    let aspect = size.x / size.y.max(1.0);
    let hammer = session.hammer();
    let time = session.sim.state(0).tick as f32 / 60.0;
    let parts = vec![
        Part::new(set.course, Mat4::IDENTITY),
        Part::new(
            set.hammer,
            Mat4::from_rotation_translation(hammer.turn, hammer.at),
        ),
        Part::new(
            set.gear,
            Mat4::from_rotation_translation(Quat::from_rotation_y(time * 0.5), GEAR),
        ),
    ];
    let balls = (0..session.seats.len()).map(|i| ball(session, i)).collect();
    let camera = session.eye.unwrap_or_else(|| camera(focus, aspect));
    let wide =
        (camera.eye.distance(camera.target) * (camera.fov_y / 2.0).tan() * aspect.max(1.0) * 1.9)
            .clamp(11.0, 26.0);
    Toy {
        camera,
        focus: camera.target,
        reach: wide,
        parts,
        balls,
        ..light(dim)
    }
}

/// The room everything stands in, with nothing in it: the sun, the sky and the coral floor.
pub(crate) fn light(dim: f32) -> Toy {
    Toy {
        camera: camera(Vec3::ZERO, 1.0),
        sun_direction: Vec3::new(-0.72, 0.34, 1.0),
        sun: Vec3::new(1.04, 0.93, 0.78) * dim,
        sky: Vec3::new(0.42, 0.42, 0.46) * dim,
        background: srgb(CORAL) * dim,
        floor: FLOOR,
        fade: (1.5, -2.6),
        focus: Vec3::ZERO,
        reach: 11.0,
        parts: Vec::new(),
        balls: Vec::new(),
        overlay: None,
    }
}

/// A player's marble.
pub(crate) fn ball(session: &Session, i: usize) -> Ball {
    let pose = session.marble(i);
    // Over a drop, what is under the glass is the floor.
    let ground = session.sim.below(pose.at);
    let wound = session.wound(i);
    Ball {
        at: pose.at,
        turn: pose.turn,
        r: MARBLE_R,
        color: color(session.seats[i].color),
        glow: wound * wound * 0.8,
        pattern: (session.seats[i].color % 4) as f32,
        ground: ground.unwrap_or((pose.at.with_z(FLOOR), Vec3::Z)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_the_screen_is_away_from_the_camera() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!(to_world(Vec2::Y).distance(Vec2::splat(half)) < 1e-6);
        assert!(to_world(Vec2::X).distance(Vec2::new(half, -half)) < 1e-6);
        // As the camera itself has it.
        let m = camera(Vec3::ZERO, 1.6).view_proj(1.6);
        let right = m.project_point3(to_world(Vec2::X).extend(0.0));
        assert!(right.x > 0.0 && right.y.abs() < 1e-4, "{right}");
    }

    #[test]
    fn the_course_is_light_enough_for_a_phone() {
        let m = course_mesh();
        let (v, t) = (m.vertices.len(), m.indices.len() / 3);
        eprintln!("course: {v} vertices, {t} triangles");
        assert!(t < 250_000, "{t} triangles");
    }
}
