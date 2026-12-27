//! What a marble looks like while it is steel, rubber or magnet, each with a band of its player's
//! colour round it; a ghost stays glass and glows pale. A token on the floor is a small one of the
//! same over a glowing ring. For its last two seconds a power blinks.

use gfg_scene::srgb;
use gfg_toy::mesh::At;
use gfg_toy::{ease, Ball, Material, Mesh, MeshId, Part, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::arena::TOP;
use crate::course::MARBLE_R;
use crate::look;
use crate::power::{Power, PULL_REACH};
use crate::run::{Session, HZ};

pub(crate) struct PowerSet {
    steel: MeshId,
    rubber: MeshId,
    ghost: MeshId,
    magnet: MeshId,
    /// White, to be any player's colour.
    band: MeshId,
}

/// The colour a token's ring glows.
fn tint(power: Power) -> u32 {
    match power {
        Power::Steel => 0xBFD0DC,
        Power::Rubber => 0xFF6FB5,
        Power::Ghost => 0xE8F6FF,
        Power::Magnet => 0xE5352C,
    }
}

/// A slice of a ball a marble's size between two heights, -1 to 1.
fn slice(m: &mut Mesh, r: f32, from: f32, to: f32, look: (Material, Vec3)) {
    const STEPS: usize = 14;
    let edge: Vec<Vec2> = (0..=STEPS)
        .map(|i| {
            let z = from + (to - from) * i as f32 / STEPS as f32;
            Vec2::new((1.0 - z * z).max(0.0).sqrt() * r, z * r)
        })
        .collect();
    m.turned(At::flat(Vec3::ZERO), &edge, look);
}

impl PowerSet {
    pub fn new(renderer: &mut ToyRenderer) -> PowerSet {
        let mut ball = |make: &dyn Fn(&mut Mesh)| {
            let mut m = Mesh::new();
            make(&mut m);
            renderer.add(m)
        };
        let r = MARBLE_R;
        let metal = |c: u32| (Material::Metal, srgb(c));
        let paint = |c: u32| (Material::Lacquer, srgb(c));
        PowerSet {
            steel: ball(&|m| {
                m.ball(Vec3::ZERO, r, metal(0xC9D3DA));
                // Rivets round each end.
                for i in 0..12 {
                    let round = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 6.0);
                    let end = if i < 6 { 0.68 } else { -0.68 };
                    m.ball((round * 0.73).extend(end) * r, 0.05, metal(0x8D9AA3));
                }
            }),
            rubber: ball(&|m| {
                for (i, c) in [0xFF6FB5, 0xFFF4DC, 0xFF6FB5, 0xFFF4DC, 0xFF6FB5]
                    .into_iter()
                    .enumerate()
                {
                    let at = i as f32 * 0.4 - 1.0;
                    slice(m, r, at, at + 0.4, paint(c));
                }
            }),
            ghost: ball(&|m| m.ball(Vec3::ZERO, r, paint(0xF4FBFF))),
            magnet: ball(&|m| {
                slice(m, r, -1.0, -0.45, metal(0xDDE4E8));
                slice(m, r, -0.45, 0.45, paint(0xE5352C));
                slice(m, r, 0.45, 1.0, metal(0xDDE4E8));
            }),
            band: ball(&|m| slice(m, r * 1.03, -0.16, 0.16, (Material::Lacquer, Vec3::ONE))),
        }
    }

    pub fn meshes(&self) -> impl Iterator<Item = MeshId> {
        [self.steel, self.rubber, self.ghost, self.magnet, self.band].into_iter()
    }

    fn of(&self, power: Power) -> MeshId {
        match power {
            Power::Steel => self.steel,
            Power::Rubber => self.rubber,
            Power::Ghost => self.ghost,
            Power::Magnet => self.magnet,
        }
    }

    /// The token on the floor, turning over its ring.
    pub fn token(&self, session: &Session, ring: MeshId, out: &mut Vec<Part>) {
        let sim = &session.sim;
        let Some(token) = sim.token() else { return };
        let age = (sim.state(0).tick - token.since) as f32 / HZ as f32;
        let grow = ease::pop(age / 0.35);
        let at = token.tile.middle().extend(TOP);
        let place = |size: f32, up: f32, turn: Quat| {
            let size = Vec3::splat(size * grow.max(0.001));
            Mat4::from_scale_rotation_translation(size, turn, at + Vec3::Z * up)
        };
        let beat = 0.5 + 0.5 * (age * 5.0).sin();
        let mut mark = Part::new(ring, place(0.40 + 0.04 * beat, 0.04, Quat::IDENTITY));
        mark.tint = srgb(tint(token.power));
        mark.glow = 0.4 + 0.5 * beat;
        let turn = Quat::from_rotation_z(age * 2.2) * Quat::from_rotation_x(0.9);
        let mut ball = Part::new(
            self.of(token.power),
            place(0.86, 0.62 + 0.07 * (age * 3.0).sin(), turn),
        );
        ball.glow = 0.12;
        out.extend([mark, ball]);
    }

    /// Player `i`'s marble as `out`'s parts, or as glass if that is what it is.
    pub fn marble(
        &self,
        session: &Session,
        i: usize,
        ring: MeshId,
        out: &mut Vec<Part>,
    ) -> Option<Ball> {
        let mut ball = look::ball(session, i);
        let own = ball.color;
        let Some(power) = session.sim.power(i) else {
            return Some(ball);
        };
        let left = session.sim.power_left(i);
        // Glass shows through, faster as the end nears.
        if left < 2 * HZ && (left / 7).is_multiple_of(2) {
            return Some(ball);
        }
        let place = Mat4::from_rotation_translation(ball.turn, ball.at);
        let mut band = Part::new(self.band, place);
        band.tint = own;
        band.glow = 0.15;
        out.push(band);
        if power == Power::Ghost {
            ball.color = own.lerp(Vec3::ONE, 0.75);
            ball.glow = 0.55 + 0.2 * (session.seconds * 6.0).sin();
            return Some(ball);
        }
        let mut body = Part::new(self.of(power), place);
        body.glow = ball.glow;
        out.push(body);
        if power == Power::Magnet {
            // A ring closing in on it, over and over.
            let near = (session.seconds * 1.4).fract();
            let at = ball.at.with_z(TOP + 0.03);
            let size = Vec3::splat(0.45 + (PULL_REACH * 0.55 - 0.45) * (1.0 - near));
            let place = Mat4::from_scale_rotation_translation(size.with_z(0.2), Quat::IDENTITY, at);
            let mut pull = Part::new(ring, place);
            pull.tint = srgb(tint(power));
            pull.glow = 0.5;
            out.push(pull);
        }
        None
    }
}
