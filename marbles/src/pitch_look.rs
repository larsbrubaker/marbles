//! The pitch two teams play on, drawn: a maple floor with its lines and walls in each team's
//! colour, the big ball, and Core Heist's golden cores on their glowing beams. A player's marble
//! is their team's colour here, with a band and a ring in their own. The camera takes in all of
//! it, along the pitch on an upright phone.

use gfg_scene::{srgb, Camera};
use gfg_toy::mesh::{frame, At};
use gfg_toy::{ease, Ball, Material, Mesh, MeshId, Part, Toy, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::arena::TOP;
use crate::arena_look;
use crate::course::MARBLE_R;
use crate::course_look::turned_peg;
use crate::look::{self, brass, paint, FLOOR, FOV, FROM, TEAL, YELLOW};
use crate::paint::{counts, middle, ACROSS, ALONG, SIDE};
use crate::pitch::{
    self, base, end, on, team, Contest, Hold, BALL_R, CORE_R, DEEP, HALF, HOME, MOUTH, THICK, WALL,
};
use crate::run::Session;
use crate::signs::{CREAM, GOLD, PLUM};
use crate::teams::COLORS;

pub struct PitchSet {
    pub contest: Contest,
    floor: MeshId,
    ball: MeshId,
    core: MeshId,
    /// White: round a marble's middle, and round a core's.
    band: MeshId,
    core_band: MeshId,
    /// A unit bar along z, open at its ends: a beam.
    beam: MeshId,
    /// A dab of paint a little wider than its square, white.
    dab: MeshId,
}

/// What a floor to paint has round it.
const SLATE: u32 = 0x4B4F6B;

/// Eight-sided and flat: there are hundreds of them.
fn dab() -> Mesh {
    let mut m = Mesh::new();
    let look = (Material::Lacquer, Vec3::ONE);
    let mut add = |p: Vec2| m.vertex(p.extend(0.0), Vec3::Z, p.extend(0.0), look);
    add(Vec2::ZERO);
    for i in 0..8 {
        add(Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * SIDE * 0.86);
    }
    for i in 0..8 {
        m.indices.extend([0, i + 1, (i + 1) % 8 + 1]);
    }
    m
}

/// What each team goes by.
pub(crate) fn color(team: usize) -> Vec3 {
    look::color(COLORS[team])
}

/// A box on the floor from one corner to the other, `high` at its top and `thick`.
fn slab(m: &mut Mesh, [a, b]: [Vec2; 2], high: f32, thick: f32, r: f32, look: (Material, Vec3)) {
    let at = on((a + b) / 2.0) + Vec3::Z * (high - thick / 2.0);
    let along = pitch::world(Vec2::X).extend(0.0);
    m.rounded_box(At::new(at, frame(along)), (b - a).extend(thick), r, look);
}

fn floor(contest: Contest) -> Mesh {
    let mut m = Mesh::new();
    let maple = |c: u32| (Material::Wood, srgb(c));
    // Planks across it, two maples turn about, on a painted block for each end.
    const PLANKS: usize = 12;
    let wide = 2.0 * HALF.x / PLANKS as f32;
    for i in 0..PLANKS {
        let x = -HALF.x + wide * i as f32;
        let wood = maple([0xE8B68C, 0xDDA678][i % 2]);
        let plank = [
            Vec2::new(x + 0.01, -HALF.y),
            Vec2::new(x + wide - 0.01, HALF.y),
        ];
        slab(&mut m, plank, 0.0, 0.17, 0.02, wood);
    }
    // A floor to paint has no ends: its walls keep to one colour nobody is.
    let plain = |t: usize| match contest {
        Contest::Paint => (Material::Lacquer, srgb(SLATE)),
        _ => (Material::Lacquer, color(t)),
    };
    for t in 0..2 {
        let (near, far) = (0.0f32, end(t) * (HALF.x - 0.08));
        let block = [
            Vec2::new(near.min(far), -HALF.y + 0.08),
            Vec2::new(near.max(far), HALF.y - 0.08),
        ];
        slab(&mut m, block, -0.15, THICK - 0.15, 0.04, plain(t));
    }
    // Lines laid just proud of the wood: too little for a marble to feel or see over.
    let line = (Material::Lacquer, srgb(CREAM));
    let mut strip = |a: Vec2, b: Vec2, look| slab(&mut m, [a, b], 0.008, 0.02, 0.004, look);
    if contest != Contest::Paint {
        let (a, b) = (
            Vec2::new(-0.05, 0.15 - HALF.y),
            Vec2::new(0.05, HALF.y - 0.15),
        );
        strip(a, b, line);
    }
    let mut hoop = |middle: Vec2, r: f32, look: (Material, Vec3)| {
        let edge = [
            (r - 0.05, 0.0),
            (r - 0.05, 0.01),
            (r + 0.05, 0.01),
            (r + 0.05, 0.0),
        ];
        let edge: Vec<Vec2> = edge.map(Vec2::from).into_iter().rev().collect();
        m.turned(on(middle), &edge, look);
    };
    match contest {
        Contest::Football => {
            hoop(Vec2::ZERO, 1.3, line);
            for t in 0..2 {
                let s = end(t);
                let x = |a: f32, b: f32| [(a * s).min(b * s), (a * s).max(b * s)];
                // The net: its floor painted, a brass bar over its mouth.
                let [a, b] = x(HALF.x, HALF.x + DEEP);
                let net = [Vec2::new(a, -MOUTH), Vec2::new(b, MOUTH)];
                slab(&mut m, net, 0.0, THICK, 0.03, plain(t));
                let bar = |y: f32, z: f32| on(Vec2::new(HALF.x * s, y)) + Vec3::Z * z;
                let y = MOUTH + 0.02;
                let points = [bar(-y, 0.0), bar(-y, 1.62), bar(y, 1.62), bar(y, 0.0)];
                m.tube(&points, 0.085, 0.3, brass());
                let back = |y: f32, z: f32| on(Vec2::new((HALF.x + DEEP) * s, y)) + Vec3::Z * z;
                // Its cords.
                let cord = (Material::Lacquer, srgb(CREAM));
                for i in 0..=6 {
                    let y = MOUTH * (i as f32 / 3.0 - 1.0);
                    m.tube(&[bar(y, 1.6), back(y, WALL)], 0.018, 0.0, cord);
                }
                for i in 1..4 {
                    let f = i as f32 / 4.0;
                    let at = |y: f32| bar(y, 1.6).lerp(back(y, WALL), f);
                    m.tube(&[at(-MOUTH), at(MOUTH)], 0.018, 0.0, cord);
                }
            }
        }
        Contest::Paint => {}
        Contest::Heist => {
            for t in 0..2 {
                let round = |r: f32| {
                    (0..48)
                        .map(|i| Vec2::from_angle(i as f32 / 48.0 * std::f32::consts::TAU) * r)
                        .collect::<Vec<Vec2>>()
                };
                let at = |z: f32| At::flat(on(base(t)) + Vec3::Z * z);
                m.cut(at(0.0), &round(HOME), 0.02, 0.008, plain(t));
                m.cut(
                    at(0.004),
                    &round(HOME * 0.72),
                    0.02,
                    0.008,
                    (Material::Lacquer, srgb(CREAM)),
                );
                m.cut(at(0.008), &round(HOME * 0.45), 0.02, 0.008, plain(t));
            }
        }
    }
    for ([a, b], t) in contest.walls() {
        let (a, b) = (on(a), on(b));
        let at = (a + b) / 2.0 + Vec3::Z * (WALL / 2.0 - 0.02);
        let size = Vec3::new((b - a).length() + 0.2, 0.2, WALL + 0.04);
        m.rounded_box(At::new(at, frame(b - a)), size, 0.07, plain(t));
    }
    for (i, p) in contest.posts().into_iter().enumerate() {
        turned_peg(&mut m, on(p), if i == 0 { YELLOW } else { TEAL });
    }
    // What it all stands on.
    let foot = Vec3::Z * FLOOR;
    let tall = TOP - THICK - FLOOR;
    for x in [-3.6, 3.6] {
        let at = pitch::world(Vec2::new(x, 0.0)).extend(0.0) + foot;
        let r = 0.85;
        let p = [(0.0, 0.0), (r, 0.0), (r, tall), (0.0, tall)];
        m.turned(at, &p.map(Vec2::from), paint(TEAL));
    }
    m
}

/// The big ball: cream, with a plum spot at each corner of a cube and a gold one on each face.
fn big_ball() -> Mesh {
    let mut m = Mesh::new();
    m.ball(Vec3::ZERO, BALL_R, (Material::Lacquer, srgb(0xFFF6E2)));
    let mut spot = |way: Vec3, r: f32, c: u32| {
        // A small ball sunk in the big one shows a round cap.
        let deep = (BALL_R * BALL_R - r * r).sqrt();
        let small = r * 1.25;
        let at = way.normalize() * (deep - (small * small - r * r).sqrt() + 0.012);
        m.ball(at, small, (Material::Lacquer, srgb(c)));
    };
    for i in 0..8 {
        let s = |bit: usize| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
        spot(Vec3::new(s(0), s(1), s(2)), 0.2, PLUM);
    }
    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
        spot(way, 0.17, GOLD);
        spot(-way, 0.17, GOLD);
    }
    m
}

/// A belt round a ball of radius `r`.
fn belt(r: f32, high: f32, look: (Material, Vec3)) -> Mesh {
    let edge: Vec<Vec2> = (0..=8)
        .map(|i| {
            let z = high * (i as f32 / 4.0 - 1.0);
            Vec2::new((1.0 - z * z).sqrt(), z) * r
        })
        .collect();
    let mut m = Mesh::new();
    m.turned(Vec3::ZERO, &edge, look);
    m
}

impl PitchSet {
    pub fn new(contest: Contest, renderer: &mut ToyRenderer) -> PitchSet {
        let white = (Material::Lacquer, Vec3::ONE);
        let mut core = Mesh::new();
        core.ball(Vec3::ZERO, CORE_R, (Material::Metal, srgb(0xF2B63A)));
        let mut beam = Mesh::new();
        beam.turned(Vec3::ZERO, &[Vec2::X, Vec2::ONE], white);
        PitchSet {
            contest,
            floor: renderer.add(floor(contest)),
            ball: renderer.add(big_ball()),
            core: renderer.add(core),
            band: renderer.add(belt(MARBLE_R * 1.03, 0.16, white)),
            core_band: renderer.add(belt(CORE_R * 1.04, 0.3, white)),
            beam: renderer.add(beam),
            dab: renderer.add(dab()),
        }
    }

    pub fn meshes(&self) -> Vec<MeshId> {
        vec![
            self.floor,
            self.ball,
            self.core,
            self.band,
            self.core_band,
            self.beam,
            self.dab,
        ]
    }

    /// What is painted. Where two colours lap, one always lies on the other.
    fn paint(&self, session: &Session, out: &mut Vec<Part>) {
        for i in (0..ALONG * ACROSS).filter(|i| counts(*i)) {
            let Some(who) = session.sim.painted(i) else {
                continue;
            };
            // No two that lap are level, whoever's they are.
            let up = 0.010 + 0.001 * (i % ALONG % 2 + i / ALONG % 2 * 2) as f32;
            let place = Mat4::from_translation(on(middle(i)) + Vec3::Z * up);
            let mut dab = Part::new(self.dab, place);
            dab.tint = look::color(session.seats.get(who).map_or(0, |s| s.color));
            out.push(dab);
        }
    }

    /// The ball or the cores, with their beams.
    fn things(&self, session: &Session, out: &mut Vec<Part>) {
        for i in 0..session.sim.things().len() {
            let pose = session.thing(i);
            let place = Mat4::from_rotation_translation(pose.turn, pose.at);
            if self.contest == Contest::Football {
                out.push(Part::new(self.ball, place));
                continue;
            }
            let beat = 0.5 + 0.5 * (session.seconds * 5.0 + i as f32).sin();
            let mut core = Part::new(self.core, place);
            core.glow = 0.25 + 0.2 * beat;
            let mut band = Part::new(self.core_band, place);
            band.tint = color(i);
            band.glow = 0.2;
            out.extend([core, band]);
            if let Hold::Held(who, _) = session.sim.hold(i) {
                let to = session.marble(who).at;
                let way = to - pose.at;
                let long = way.length();
                if long < 0.1 {
                    continue;
                }
                // It thins as it stretches.
                let r = (0.10 / long.max(0.6)).min(0.12) * (1.0 + 0.25 * beat);
                let turn = Quat::from_rotation_arc(Vec3::Z, way / long);
                let size = Vec3::new(r, r, long);
                let place = Mat4::from_scale_rotation_translation(size, turn, pose.at);
                let mut beam = Part::new(self.beam, place);
                beam.tint = srgb(GOLD);
                beam.glow = 1.1 + 0.6 * beat;
                out.push(beam);
            }
        }
    }
}

/// Everyone on one picture of `size` pixels, lit to `dim` of full; the pitch is moved `aside` on
/// the screen, in shares of what shows of it. On a player's upright phone it runs up the screen,
/// their own end nearest (`Session::turned`), seen from higher so all of it is there.
pub fn toy(session: &Session, set: &look::Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    let aspect = size.x / size.y.max(1.0);
    let half = (FOV / 2.0).to_radians().tan();
    let ends = HALF.x
        + if session.mode.contest() == Some(Contest::Football) {
            DEEP
        } else {
            0.2
        };
    let room = 1.0 + aside.abs().max_element();
    let (from, target, distance) = if session.turned {
        let from = pitch::world(-Vec2::X * 0.75).extend(1.5);
        // Its near end is the widest part of the picture.
        let far = (HALF.y + 0.3) / (half * aspect) + ends * 0.45;
        (from, on(Vec2::X * -0.5), far.max(ends * 0.95 / half))
    } else {
        // The far side of it is smaller than the near, and the scores have the top.
        let across = ends + 0.35;
        let far = (across * 1.06 * room / (half * aspect)).max(HALF.y * 1.32 / half);
        let middle = Vec2::new(aside.x * across, 0.35 + aside.y * HALF.y);
        (FROM, on(middle), far)
    };
    let camera = session.eye.unwrap_or(Camera {
        eye: target + from.normalize() * distance,
        target,
        fov_y: FOV.to_radians(),
        near: 1.0,
        far: distance + 60.0,
    });
    let mut parts = Vec::new();
    let mut balls: Vec<Ball> = Vec::new();
    if let Some(set) = set.pitch() {
        parts.push(Part::new(set.floor, Mat4::IDENTITY));
        set.things(session, &mut parts);
        set.paint(session, &mut parts);
    }
    for (i, seat) in session.seats.iter().enumerate() {
        let mut ball = look::ball(session, i);
        let teams = session.mode.contest().is_some();
        if teams {
            ball.color = color(team(i));
        }
        if let (Some(set), true) = (set.pitch(), teams && !seat.bot) {
            let place = Mat4::from_rotation_translation(ball.turn, ball.at);
            let mut band = Part::new(set.band, place);
            band.tint = look::color(seat.color);
            band.glow = 0.25;
            parts.push(band);
        }
        // A ring under each person, so nobody loses their own.
        if !seat.bot && !session.sim.state(i).falling() {
            let beat = ease::smooth(0.5 + 0.5 * (session.seconds * 4.0).sin());
            let at = ball.at.with_z(TOP + 0.02);
            let size = Vec3::new(1.0, 1.0, 0.3) * (0.46 + 0.05 * beat);
            let place = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, at);
            let mut ring = Part::new(set.signs.hoop, place);
            ring.tint = look::color(seat.color);
            ring.glow = 0.5;
            parts.push(ring);
        }
        balls.push(ball);
    }
    for spark in &session.sparks {
        arena_look::burst(&mut parts, set.signs.star, spark);
    }
    Toy {
        camera,
        parts,
        balls,
        focus: Vec3::Z * TOP,
        reach: 13.0,
        ..look::light(dim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::run::Action;
    use agg_gui::text::Font;

    #[test]
    fn a_push_goes_the_way_it_looks_and_all_the_pitch_shows() {
        let font = Font::from_slice(crate::view::FONT).expect("the game's font");
        let set = look::build(&mut ToyRenderer::new(), &font);
        for size in [Vec2::new(1280.0, 720.0), Vec2::new(390.0, 780.0)] {
            for contest in [Contest::Heist, Contest::Football] {
                let mut s = Session::new();
                s.act(Action::Mode(Mode::Team(contest)));
                s.turn(size);
                let see = toy(&s, &set, size, Vec2::ZERO, 1.0)
                    .camera
                    .view_proj(size.x / size.y);
                let at = |p: Vec3| see.project_point3(p).truncate();
                for push in [Vec2::X, Vec2::Y] {
                    let went = at(on(Vec2::ZERO) + s.way(push).extend(0.0)) - at(on(Vec2::ZERO));
                    assert!(
                        went.normalize().dot(push) > 0.95,
                        "{size}: {push} went {went}"
                    );
                }
                for corner in [
                    HALF,
                    -HALF,
                    Vec2::new(HALF.x, -HALF.y),
                    Vec2::new(-HALF.x, HALF.y),
                ] {
                    let p = at(on(corner));
                    // The scores have the top of it.
                    assert!(
                        p.x.abs() < 1.0 && p.y > -1.0 && p.y < 0.86,
                        "{size}: {corner} at {p}"
                    );
                }
            }
        }
    }
}
