//! Where two teams play: a long maple floor with an end for each, walled all round for football
//! and open along its sides for Core Heist, where a carrier can be sent over the edge. Here are
//! its shape and its pieces in the physics; `pitch_rules` plays the two games on it.
//!
//! Its own measure is the screen's: x along it to the right, y up the picture. `world` turns one
//! into the other.

use box3d_rust::body::{body_get_linear_velocity, create_body};
use box3d_rust::geometry::Sphere;
use box3d_rust::hull::make_box_hull;
use box3d_rust::mesh::{create_mesh, MeshDef};
use box3d_rust::shape::{create_hull_shape, create_mesh_shape, create_sphere_shape};
use box3d_rust::types::{default_body_def, default_shape_def, BodyType};
use box3d_rust::world::World;
use box3d_rust::{BodyId, ShapeId};
use glam::{Vec2, Vec3};

use crate::arena::TOP;
use crate::course::MARBLE_R;
use crate::physics::{add_post, bq, bv, frame, gv, wood, COURSE, MARBLE};
use crate::roads::TOUCHING;

/// Half its length and half its breadth.
pub const HALF: Vec2 = Vec2::new(6.6, 3.8);
pub const THICK: f32 = 0.5;
/// How much of each corner a football pitch cuts off, so the ball never sticks there.
pub(crate) const CORNER: f32 = 1.3;
/// Half a goal's mouth, and how deep it is.
pub const MOUTH: f32 = 1.75;
pub const DEEP: f32 = 1.1;
/// How high a wall looks. In the physics it is higher: nothing hops out.
pub const WALL: f32 = 0.42;
const WALL_THICK: f32 = 0.2;
const WALL_HIGH: f32 = 2.0;
/// Where each team's core stands from the middle, and how far round it is home.
pub const BASE: f32 = 5.3;
pub const HOME: f32 = 1.05;
/// Below this something has fallen off.
pub const OUT: f32 = crate::arena::OUT;
/// The share of a shove one gives a friend.
pub(crate) const FRIENDLY: f32 = 0.35;

pub const BALL_R: f32 = 0.62;
pub const BALL_KG: f32 = 0.7;
pub const CORE_R: f32 = 0.36;
pub const CORE_KG: f32 = 1.3;

/// What is played on a pitch: by two teams, but for the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contest {
    /// Drag the other team's core home.
    Heist,
    /// Knock the big ball into their net.
    Football,
    /// No teams: a floor to paint (`paint`), walled all round.
    Paint,
}

/// Which team a player is in: turn about, so a table's worth of people split evenly.
pub fn team(who: usize) -> usize {
    who % 2
}

/// -1 for the end on the left, which is the first team's, 1 for the other.
pub fn end(team: usize) -> f32 {
    if team == 0 {
        -1.0
    } else {
        1.0
    }
}

/// A point of the pitch, or a way along it, in the world.
pub fn world(p: Vec2) -> Vec2 {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    Vec2::new((p.x + p.y) * D, (p.y - p.x) * D)
}

/// The other way about.
pub fn local(p: Vec2) -> Vec2 {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    Vec2::new((p.x - p.y) * D, (p.x + p.y) * D)
}

/// A spot on the floor.
pub fn on(p: Vec2) -> Vec3 {
    world(p).extend(TOP)
}

impl Contest {
    /// The floor in rectangles that share their corners: low corner and high.
    pub fn floor(self) -> Vec<[Vec2; 2]> {
        let mut out = vec![[-HALF, HALF]];
        if self == Contest::Football {
            let rows = [-HALF.y, -MOUTH, MOUTH, HALF.y];
            out = (rows.windows(2))
                .map(|r| [Vec2::new(-HALF.x, r[0]), Vec2::new(HALF.x, r[1])])
                .collect();
            let far = HALF.x + DEEP;
            out.push([Vec2::new(-far, -MOUTH), Vec2::new(-HALF.x, MOUTH)]);
            out.push([Vec2::new(HALF.x, -MOUTH), Vec2::new(far, MOUTH)]);
        }
        out
    }

    /// The walls' middle lines on the right half; the left is its mirror.
    fn half_walls(self) -> Vec<[Vec2; 2]> {
        let (x, y) = (HALF.x, HALF.y);
        let v = Vec2::new;
        match self {
            Contest::Football => {
                let mut out = Vec::new();
                for s in [-1.0, 1.0] {
                    out.push([v(0.0, y * s), v(x - CORNER, y * s)]);
                    out.push([v(x - CORNER, y * s), v(x, (y - CORNER) * s)]);
                    out.push([v(x, (y - CORNER) * s), v(x, MOUTH * s)]);
                    out.push([v(x, MOUTH * s), v(x + DEEP, MOUTH * s)]);
                }
                out.push([v(x + DEEP, -MOUTH), v(x + DEEP, MOUTH)]);
                out
            }
            Contest::Paint => {
                let mut out = vec![[v(x, CORNER - y), v(x, y - CORNER)]];
                for s in [-1.0, 1.0] {
                    out.push([v(0.0, y * s), v(x - CORNER, y * s)]);
                    out.push([v(x - CORNER, y * s), v(x, (y - CORNER) * s)]);
                }
                out
            }
            Contest::Heist => {
                // Its ends, and a little way along each side: past that there is only the edge.
                let mut out = vec![[v(x, -y), v(x, y)]];
                for s in [-1.0, 1.0] {
                    out.push([v(x - 2.4, y * s), v(x, y * s)]);
                }
                out
            }
        }
    }

    /// Every wall's middle line, and whose end it is at.
    pub fn walls(self) -> Vec<([Vec2; 2], usize)> {
        let right = self.half_walls();
        let flip = |p: Vec2| Vec2::new(-p.x, p.y);
        let left: Vec<_> = right
            .iter()
            .map(|[a, b]| ([flip(*a), flip(*b)], 0))
            .collect();
        right.into_iter().map(|w| (w, 1)).chain(left).collect()
    }

    pub fn posts(self) -> Vec<Vec2> {
        match self {
            Contest::Football => Vec::new(),
            Contest::Paint => [(-2.6, 0.0), (0.0, 1.6), (0.0, -1.6), (2.6, 0.0)]
                .map(Vec2::from)
                .to_vec(),
            Contest::Heist => [
                (0.0, 0.0),
                (-2.3, 1.7),
                (-2.3, -1.7),
                (2.3, 1.7),
                (2.3, -1.7),
            ]
            .map(Vec2::from)
            .to_vec(),
        }
    }

    /// Where player `i` of `players` starts: their team in a line across their half.
    pub fn start(self, i: usize, players: usize) -> Vec3 {
        let mates = (players + 1 - team(i)) / 2;
        let y = (i as f32 / 2.0).floor() - (mates as f32 - 1.0) / 2.0;
        on(Vec2::new(end(team(i)) * 3.7, y * 1.6)) + Vec3::Z * MARBLE_R
    }
}

/// Where a core belongs.
pub fn base(team: usize) -> Vec2 {
    Vec2::new(end(team) * BASE, 0.0)
}

/// Something round that rolls about and is nobody's marble.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loose {
    pub body: BodyId,
    pub shape: ShapeId,
}

/// How a team's core is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Home,
    /// On a player's beam, since this tick.
    Held(usize, u32),
    /// Let go somewhere, at this tick.
    Loose(u32),
}

/// The pitch in play.
#[derive(Clone)]
pub(crate) struct Pitch {
    pub contest: Contest,
    /// The big ball, or each team's core.
    pub things: Vec<Loose>,
    pub holds: [Hold; 2],
    /// The tick of GO: nothing counts before.
    pub live: Option<u32>,
    /// When everyone goes back to their places, after a goal.
    pub kick_off: Option<u32>,
    /// Who of each team touched the ball last.
    pub last: [Option<usize>; 2],
    pub goals: [u32; 2],
}

fn add_loose(world: &mut World, at: Vec3, r: f32, kg: f32, bounce: f32) -> Loose {
    let mut d = default_body_def();
    d.type_ = BodyType::Dynamic;
    d.position = bv(at);
    d.is_bullet = true;
    d.allow_fast_rotation = true;
    let body = create_body(world, &d);
    let ball = Sphere {
        center: bv(Vec3::ZERO),
        radius: r,
    };
    let mut def = default_shape_def();
    def.density = kg / (4.0 / 3.0 * std::f32::consts::PI * r.powi(3));
    def.base_material.friction = 0.7;
    def.base_material.restitution = bounce;
    // Of the marbles' kind, so nobody's glass shows it as the floor.
    def.filter.category_bits = MARBLE;
    def.filter.mask_bits = COURSE | MARBLE;
    def.enable_hit_events = true;
    let shape = create_sphere_shape(world, body, &def, &ball);
    Loose { body, shape }
}

/// The floor and the sides under it as one mesh.
fn add_floor(world: &mut World, body: BodyId, contest: Contest) {
    let mut def = MeshDef {
        weld_vertices: true,
        weld_tolerance: TOUCHING,
        identify_edges: true,
        ..MeshDef::default()
    };
    let mut add = |t: [Vec3; 3]| {
        let n = def.indices.len() as i32;
        def.vertices.extend(t.map(bv));
        def.indices.extend([n, n + 1, n + 2]);
    };
    let cells = contest.floor();
    for [a, b] in &cells {
        let around = [*a, Vec2::new(b.x, a.y), *b, Vec2::new(a.x, b.y)];
        let corner = around.map(on);
        add([corner[0], corner[1], corner[2]]);
        add([corner[0], corner[2], corner[3]]);
        for k in 0..4 {
            let (p, q) = (around[k], around[(k + 1) % 4]);
            // Nothing beyond this edge: it has a side.
            let beyond = (p + q) / 2.0 + (q - p).perp().normalize() * -0.01;
            if !cells
                .iter()
                .any(|[a, b]| beyond.cmpge(*a).all() && beyond.cmple(*b).all())
            {
                let (p, q, down) = (on(p), on(q), Vec3::Z * THICK);
                add([p, p - down, q - down]);
                add([p, q - down, q]);
            }
        }
    }
    let mesh = create_mesh(&def, None).expect("the pitch makes a mesh");
    create_mesh_shape(world, body, &wood(), &mesh, bv(Vec3::ONE));
}

impl Pitch {
    pub fn new(world: &mut World, contest: Contest) -> Pitch {
        let ground = create_body(world, &default_body_def());
        add_floor(world, ground, contest);
        for ([a, b], _) in contest.walls() {
            let (a, b) = (on(a), on(b));
            let mut d = default_body_def();
            d.position = bv((a + b) / 2.0 + Vec3::Z * (WALL_HIGH / 2.0));
            d.rotation = bq(frame(b - a));
            let body = create_body(world, &d);
            let long = (b - a).length() / 2.0 + WALL_THICK / 2.0;
            let hull = make_box_hull(long, WALL_THICK / 2.0, WALL_HIGH / 2.0);
            let mut def = wood();
            def.base_material.friction = 0.1;
            def.base_material.restitution = 0.6;
            create_hull_shape(world, body, &def, &hull.base);
        }
        for p in contest.posts() {
            add_post(world, ground, on(p), 0.8);
        }
        let things = match contest {
            Contest::Football => {
                vec![add_loose(
                    world,
                    on(Vec2::ZERO) + Vec3::Z * BALL_R,
                    BALL_R,
                    BALL_KG,
                    0.75,
                )]
            }
            Contest::Paint => Vec::new(),
            Contest::Heist => [0, 1]
                .map(|t| add_loose(world, on(base(t)) + Vec3::Z * CORE_R, CORE_R, CORE_KG, 0.2))
                .to_vec(),
        };
        Pitch {
            contest,
            things,
            holds: [Hold::Home; 2],
            live: None,
            kick_off: None,
            last: [None; 2],
            goals: [0; 2],
        }
    }

    pub fn ball_shape(&self) -> Option<ShapeId> {
        let ball = self.contest == Contest::Football;
        self.things.first().filter(|_| ball).map(|b| b.shape)
    }

    pub fn velocity(&self, world: &World, thing: usize) -> Vec3 {
        gv(body_get_linear_velocity(world, self.things[thing].body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pitch_lies_across_the_picture() {
        for p in [Vec2::X, Vec2::Y, Vec2::new(2.0, -0.7)] {
            assert!(world(p).distance(crate::look::to_world(p)) < 1e-5);
            assert!(local(world(p)).distance(p) < 1e-5);
        }
    }

    #[test]
    fn everyone_starts_on_their_own_side_clear_of_all() {
        for contest in [Contest::Heist, Contest::Football, Contest::Paint] {
            for players in 1..=8 {
                for i in 0..players {
                    let at = contest.start(i, players);
                    let p = local(at.truncate());
                    assert!(p.x * end(team(i)) > 1.0 && p.y.abs() < HALF.y - 0.6, "{p}");
                    assert!(contest.posts().iter().all(|q| q.distance(p) > 0.8), "{p}");
                    assert!((0..i).all(|k| contest.start(k, players).distance(at) > 1.0));
                }
            }
        }
    }
}
