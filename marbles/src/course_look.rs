//! A course drawn: everything on it that never moves as one mesh, and its toys, a mesh each. The
//! shapes are what `course` says and no more, so what is rolled on is what is seen.

use gfg_scene::srgb;
use gfg_toy::mesh::{frame, At};
use gfg_toy::{Material, Mesh, MeshId, Part, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::course::{
    self, both_sides, ramp, Course, Kind, Look, Map, Rail, Road, Surface, Top, Toy,
};
use crate::look::{brass, paint, wood, FLOOR, MAPLE, RED, ROPE, TEAL, YELLOW};
use crate::run::Session;
use crate::toys::BAR_R;

/// One course's meshes.
pub(crate) struct CourseSet {
    pub map: Map,
    course: MeshId,
    toys: Vec<MeshId>,
    gear: MeshId,
    chevron: MeshId,
}

impl CourseSet {
    pub fn new(map: Map, renderer: &mut ToyRenderer) -> CourseSet {
        let course = map.course();
        CourseSet {
            map,
            course: renderer.add(course_mesh(course)),
            toys: (course.toys.iter())
                .map(|t| renderer.add(toy_mesh(t, &course.look)))
                .collect(),
            gear: renderer.add(gear_mesh()),
            chevron: renderer.add(chevron()),
        }
    }

    pub fn meshes(&self) -> Vec<MeshId> {
        let own = [self.course, self.gear, self.chevron];
        own.into_iter().chain(self.toys.iter().copied()).collect()
    }

    /// Everything but the marbles, `time` seconds in.
    pub fn parts(&self, session: &Session, time: f32) -> Vec<Part> {
        let course = self.map.course();
        let mut parts = vec![Part::new(self.course, Mat4::IDENTITY)];
        for (i, mesh) in self.toys.iter().enumerate() {
            let at = session.toy(i);
            let place = Mat4::from_rotation_translation(at.turn, at.at);
            parts.push(Part::new(*mesh, place));
        }
        for at in &course.gears {
            let place = Mat4::from_rotation_translation(Quat::from_rotation_y(time * 0.5), *at);
            parts.push(Part::new(self.gear, place));
        }
        for road in &course.roads {
            if let Surface::Belt(flow) = road.surface {
                self.belt(&mut parts, road, flow, time);
            }
        }
        parts
    }

    /// Chevrons riding a belt, the way it goes and as fast.
    fn belt(&self, parts: &mut Vec<Part>, road: &Road, flow: Vec2, time: f32) {
        const APART: f32 = 1.1;
        let along = road.b - road.a;
        let long = along.length();
        let speed = flow.dot(along.truncate().normalize());
        let way = along * speed.signum();
        let turn = frame(way);
        let moved = (time * speed).rem_euclid(APART);
        let mut run = moved;
        while run < long {
            // Out of one end and into the other, not past them.
            let near = run.min(long - run);
            let size = ((near - 0.15) / 0.35).clamp(0.0, 1.0);
            if size > 0.01 {
                let at = road.a + along / long * run + turn * Vec3::Z * 0.004;
                let place = Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, at);
                parts.push(Part::new(self.chevron, place));
            }
            run += APART;
        }
    }
}

/// An arrow head on a belt, pointing along x.
fn chevron() -> Mesh {
    let mut m = Mesh::new();
    let look = paint(YELLOW);
    for side in [-1.0f32, 1.0] {
        let turn = Quat::from_rotation_z(side * 2.45);
        let at = Vec3::new(0.14, side * 0.02, 0.0) + turn * Vec3::X * 0.3;
        m.rounded_box(At::new(at, turn), Vec3::new(0.62, 0.13, 0.02), 0.008, look);
    }
    m
}

fn course_mesh(course: &Course) -> Mesh {
    let mut m = Mesh::new();
    let look = &course.look;
    for (n, r) in course.roads.iter().enumerate() {
        match (r.kind, r.surface) {
            (Kind::Bridge, _) => {}
            (_, Surface::Glass) => pane(&mut m, r),
            (Kind::Plank, _) => plank(&mut m, r),
            (_, Surface::Jelly) => jelly(&mut m, r),
            _ => road(&mut m, r, n, look),
        }
    }
    legs(&mut m, &course.roads, look);
    rails(&mut m, &course.rails);
    for (i, peg) in course.pegs.iter().enumerate() {
        let cap = look.blocks[i % 2];
        if peg.kick > 0.0 {
            bumper(&mut m, peg.at, cap);
        } else {
            turned_peg(&mut m, peg.at, cap);
        }
    }
    for toy in &course.toys {
        match *toy {
            Toy::Hammer { axle, side, .. } => gallows(&mut m, axle, side),
            Toy::Sweeper { at, .. } | Toy::Flipper { at, .. } => {
                let hub = [(0.34, 0.0), (0.34, 0.05), (0.28, 0.09), (0.0, 0.09)];
                m.turned(at, &hub.map(Vec2::from), brass());
            }
            Toy::Shuttle { .. } => {}
        }
    }
    if let Some(over) = course.bridge {
        bridge(&mut m, over);
    }
    arch(&mut m, course.ring);
    for at in &course.gears {
        gear_stand(&mut m, *at);
    }
    m
}

/// A sheet of pale glass in a brass frame, with nothing under it but two bearers.
fn pane(m: &mut Mesh, r: &Road) {
    let along = r.b - r.a;
    let turn = frame(along);
    let up = turn * Vec3::Z;
    let long = along.length();
    let middle = (r.a + r.b) / 2.0;
    let sheet = Vec3::new(long + 0.004, r.width - 0.02, 0.14);
    let ice = (Material::Lacquer, srgb(0xBFEDE6));
    m.rounded_box(At::new(middle - up * 0.07, turn), sheet, 0.03, ice);
    // Leads across it, just proud of nothing: they mark its slope and speed.
    let panes = (long / 1.5).round().max(1.0);
    for i in 1..panes as u32 {
        let x = long * (i as f32 / panes - 0.5);
        let at = middle + turn * Vec3::new(x, 0.0, -0.003);
        m.rounded_box(
            At::new(at, turn),
            Vec3::new(0.05, r.width - 0.1, 0.012),
            0.004,
            (Material::Lacquer, srgb(0x6CC2B4)),
        );
    }
    for side in [-1.0f32, 1.0] {
        let edge = Vec3::new(0.0, side * (r.width / 2.0 - 0.02), -0.09);
        let at = At::new(middle + turn * edge, turn);
        m.rounded_box(at, Vec3::new(long, 0.09, 0.16), 0.03, brass());
        let bearer = Vec3::new(0.0, side * r.width * 0.28, -0.24);
        let at = At::new(middle + turn * bearer, turn);
        m.rounded_box(at, Vec3::new(long - 0.1, 0.14, 0.22), 0.04, wood());
    }
}

/// A fat cushion of jelly on a painted tray.
fn jelly(m: &mut Mesh, r: &Road) {
    let middle = (r.a + r.b) / 2.0;
    let long = r.a.distance(r.b);
    let turn = frame(r.b - r.a);
    let up = turn * Vec3::Z;
    let pink = (Material::Lacquer, srgb(0xFF6FB5));
    let size = Vec3::new(long, r.width, 0.5);
    m.rounded_box(At::new(middle - up * 0.25, turn), size, 0.2, pink);
    let ring = Vec3::new(long * 0.62, r.width * 0.62, 0.03);
    let pale = (Material::Lacquer, srgb(0xFFB3D9));
    m.rounded_box(At::new(middle + up * 0.002, turn), ring, 0.012, pale);
    let tray = Vec3::new(long + 0.12, r.width + 0.12, 0.2);
    m.rounded_box(At::new(middle - up * 0.5, turn), tray, 0.05, paint(YELLOW));
}

/// A bumper: a fat enamel mushroom with a pale band.
fn bumper(m: &mut Mesh, at: Vec3, cap: u32) {
    let r = course::PEG_R;
    let post = [(r, -0.1), (r, 0.46)].map(Vec2::from);
    m.turned(at, &post, paint(0xFFF3DC));
    let top = [
        (r * 0.9, 0.44),
        (r + 0.13, 0.46),
        (r + 0.17, 0.54),
        (r + 0.14, 0.66),
        (r, 0.76),
        (r * 0.5, 0.83),
        (0.0, 0.85),
    ];
    m.turned(at, &top.map(Vec2::from), paint(cap));
    let foot = [(r + 0.12, 0.0), (r + 0.12, 0.05), (r, 0.09)].map(Vec2::from);
    m.turned(at, &foot, brass());
}

/// A moving toy about its own middle.
fn toy_mesh(toy: &Toy, look: &Look) -> Mesh {
    let mut m = Mesh::new();
    match *toy {
        Toy::Hammer { .. } => return hammer_mesh(),
        Toy::Sweeper { arm, .. } => {
            let end = Vec3::X * (arm - BAR_R);
            m.tube(&[-end, end], BAR_R, 0.0, paint(look.blocks[2]));
            for x in [-1.0f32, 1.0] {
                m.ball(end * x, BAR_R * 1.12, brass());
                let band = [end * x * 0.45, end * x * 0.62];
                m.tube(&band, BAR_R * 1.05, 0.0, paint(RED));
            }
            let hub = [
                (0.0, -0.3),
                (0.27, -0.3),
                (0.27, 0.3),
                (0.2, 0.36),
                (0.0, 0.38),
            ];
            m.turned(Vec3::ZERO, &hub.map(Vec2::from), paint(TEAL));
        }
        Toy::Flipper { long, .. } => {
            let end = Vec3::X * (long - BAR_R);
            m.tube(&[Vec3::ZERO, end], BAR_R, 0.0, paint(0xFFF3DC));
            m.ball(end, BAR_R, paint(0xFFF3DC));
            let grip = [end * 0.35, end * 0.96];
            m.tube(&grip, BAR_R * 1.06, 0.0, paint(RED));
            let hub = [
                (0.0, -0.3),
                (0.3, -0.3),
                (0.3, 0.24),
                (0.22, 0.32),
                (0.0, 0.34),
            ];
            m.turned(Vec3::ZERO, &hub.map(Vec2::from), paint(look.blocks[1]));
        }
        Toy::Shuttle { a, b, half, .. } => {
            let along = (b - a).truncate().abs();
            let (way, long, wide) = match along.x > along.y {
                true => (Vec3::X, half.x, half.y),
                false => (Vec3::Y, half.y, half.x),
            };
            let floor = ramp(-way * long, way * long, wide * 2.0, Kind::Deck);
            road(&mut m, &floor, 1, look);
            rails(&mut m, &both_sides(&floor));
        }
    }
    m
}

const TOP: f32 = 0.16;

/// What a road is topped with.
fn top(r: &Road, look: &Look) -> (Material, Vec3) {
    if matches!(r.surface, Surface::Belt(_)) {
        return (Material::Lacquer, srgb(0x2B3440));
    }
    match look.top {
        Top::Maple => (Material::Boards, srgb(MAPLE)),
        Top::Tin => (Material::Metal, srgb(0xB9CBD6)),
        Top::Enamel => (Material::Lacquer, srgb(0x33309C)),
    }
}

/// A road: a boarded maple top over a row of painted blocks.
fn road(m: &mut Mesh, r: &Road, n: usize, look: &Look) {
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
        top(r, look),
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
                    0 | 3 => paint(look.blocks[0]),
                    1 => paint(look.blocks[1]),
                    2 => paint(look.blocks[2]),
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
fn legs(m: &mut Mesh, roads: &[Road], look: &Look) {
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
            let c = [look.blocks[2], look.blocks[1], look.blocks[0]];
            band(tall - 0.5, 0.5, 0.22, c[n % 3]);
            band(tall - 1.6, 0.34, 0.10, c[(n + 1) % 3]);
            band(0.0, 0.5, 0.2, c[(n + 2) % 3]);
            n += 1;
        }
    }
}

/// Brass bars on brass posts. Rails that meet are one bar bent round the corner.
fn rails(m: &mut Mesh, all: &[Rail]) {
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
fn gallows(m: &mut Mesh, axle: Vec3, side: bool) {
    // Off to the far side, whichever way the hammer swings.
    let out = if side { Vec3::X } else { Vec3::Y };
    let turned = |s: Vec3| if side { Vec3::new(s.y, s.x, s.z) } else { s };
    let post = axle + out * 2.45;
    // Beside a road over open floor it stands on that.
    let foot = match side {
        true => post.with_z(FLOOR),
        false => post - Vec3::Z * 4.4,
    };
    let tall = post.z - foot.z + 0.5;
    m.rounded_box(
        (foot + post) / 2.0 + Vec3::Z * 0.2,
        turned(Vec3::new(0.5, 0.42, tall)),
        0.07,
        paint(TEAL),
    );
    m.rounded_box(
        foot + Vec3::Z * 1.4,
        turned(Vec3::new(0.8, 0.56, 0.36)),
        0.06,
        paint(YELLOW),
    );
    m.tube(&[axle - out * 0.42, post + out * 0.36], 0.11, 0.0, brass());
    m.ball(post + out * 0.36, 0.17, brass());
    let brace = [post - Vec3::Z * 0.95, post - out * 0.95];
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

/// What a big gear turns on, over the open middle of a course.
fn gear_stand(m: &mut Mesh, gear: Vec3) {
    for y in [-0.62f32, 0.62] {
        let at = gear + Vec3::Y * y;
        let foot = Vec3::new(at.x, at.y, FLOOR);
        let tall = gear.z - FLOOR;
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
        &[gear - Vec3::Y * 0.95, gear + Vec3::Y * 0.95],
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
fn bridge(m: &mut Mesh, over_at: fn(f32) -> Vec3) {
    const PLANKS: u32 = 15;
    let half = course::BRIDGE_WIDE / 2.0;
    for i in 0..PLANKS {
        let (a, b) = (
            over_at(i as f32 / PLANKS as f32),
            over_at((i + 1) as f32 / PLANKS as f32),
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
        let over = |t: f32, high: f32| over_at(t) + Vec3::new(side * (half + 0.06), 0.0, high);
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
fn arch(m: &mut Mesh, ring: Vec3) {
    let deck = ring.z - course::RING_OVER;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_course_is_light_enough_for_a_phone() {
        for map in Map::ALL {
            let from = std::time::Instant::now();
            let m = course_mesh(map.course());
            let (v, t) = (m.vertices.len(), m.indices.len() / 3);
            let (kb, ms) = (m.bytes() / 1024, from.elapsed().as_secs_f32() * 1e3);
            println!("{map:?}: {v} vertices, {t} triangles, {kb} KB, made in {ms:.1} ms");
            assert!(t < 250_000, "{map:?}: {t} triangles");
        }
    }
}
