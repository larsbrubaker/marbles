//! The phone as a controller: a tray in the player's colour, trimmed in brass, with their own
//! glass marble in a maple dish for a stick and a big dome for the button. It is a small scene
//! like the course (z up toward the player, 10 units from the near edge to the far), so the light,
//! the shadows and the glass are the game's own.
//!
//! What moves during play is only what the thumbs do (the marble rolls, the dome sinks, the lamps
//! count the wind-up); the rest waits for the moments between: the start, a checkpoint, a fall,
//! the finish. The player is looking at the TV.

use gfg_scene::{srgb, Camera};
use gfg_toy::ease;
use gfg_toy::mesh::At;
use gfg_toy::{Ball, Material, Mesh, MeshId, Part, Toy, ToyRenderer};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};

use crate::look::{color, COLORS};
use crate::run::{time, Session};
use crate::signs::{self, Line, Signs, Stand, CREAM, GOLD, PLUM, RED};

const LAMPS: usize = 12;
/// The dish's radius, the marble's, and how far the marble's middle travels.
const DISH: f32 = 3.05;
const MARBLE: f32 = 1.42;
const TRAVEL: f32 = 1.30;

pub struct Pad {
    tray: MeshId,
    dish: MeshId,
    well: MeshId,
    lamp: MeshId,
    plaque: MeshId,
    rail: MeshId,
}

impl Pad {
    pub fn new(renderer: &mut ToyRenderer) -> Pad {
        let brass = (Material::Metal, srgb(0xDDAE58));
        let maple = (Material::Wood, srgb(0xE8B68C));
        let points = |p: &[(f32, f32)]| p.iter().copied().map(Vec2::from).collect::<Vec<_>>();

        let mut tray = Mesh::new();
        // Bigger than any screen; the picture's edge cuts it.
        tray.rounded_box(
            Vec3::Z * -0.5,
            Vec3::new(40.0, 24.0, 1.0),
            0.1,
            (Material::Lacquer, Vec3::ONE),
        );

        // The dish: a broad maple rim, a hollow, and brass where they meet.
        let mut dish = Mesh::new();
        let mut rim = vec![(DISH + 0.62, 0.0)];
        rim.extend((0..=6).map(|i| {
            let a = i as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
            (DISH + 0.44 + 0.18 * a.cos(), 0.36 + 0.18 * a.sin())
        }));
        rim.extend((0..=5).map(|i| {
            let a = i as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            (DISH + 0.10 - 0.12 * a.sin(), 0.42 + 0.12 * a.cos())
        }));
        dish.turned(Vec3::ZERO, &points(&rim), maple);
        let hollow: Vec<(f32, f32)> = (0..=14)
            .map(|i| {
                let t = 1.0 - i as f32 / 14.0;
                (DISH * t, 0.06 + 0.40 * t * t * t * t)
            })
            .collect();
        dish.turned(
            Vec3::ZERO,
            &points(&hollow),
            (Material::Wood, srgb(0xD99F72)),
        );
        let circle = |r: f32, z: f32| {
            (0..=64)
                .map(|i| (Vec2::from_angle(i as f32 / 64.0 * std::f32::consts::TAU) * r).extend(z))
                .collect::<Vec<Vec3>>()
        };
        dish.tube(&circle(DISH + 0.02, 0.50), 0.085, 0.0, brass);

        // What the dome sits in, with a seat for each lamp.
        let mut well = Mesh::new();
        let r = 2.75;
        let mut wall = vec![(r + 0.42, 0.0)];
        wall.extend((0..=6).map(|i| {
            let a = i as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
            (r + 0.26 + 0.16 * a.cos(), 0.28 + 0.16 * a.sin())
        }));
        wall.extend([(r - 0.62, 0.44), (r - 0.70, 0.36), (r - 0.70, 0.0)]);
        well.turned(Vec3::ZERO, &points(&wall), maple);

        let mut lamp = Mesh::new();
        lamp.ball(Vec3::ZERO, 0.17, (Material::Lacquer, Vec3::ONE));

        let mut plaque = Mesh::new();
        plaque.rounded_box(Vec3::Z * 0.10, Vec3::new(4.9, 1.95, 0.42), 0.2, brass);
        plaque.rounded_box(Vec3::Z * 0.22, Vec3::new(4.6, 1.65, 0.3), 0.12, maple);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0f32)] {
            let at = Vec3::new(x * 2.08, y * 0.60, 0.36);
            plaque.turned(
                At::flat(at),
                &points(&[(0.09, 0.0), (0.085, 0.03), (0.0, 0.05)]),
                brass,
            );
        }
        let mut rail = Mesh::new();
        rail.tube(&[Vec3::X * -30.0, Vec3::X * 30.0], 0.13, 0.0, brass);
        Pad {
            tray: renderer.add(tray),
            dish: renderer.add(dish),
            well: renderer.add(well),
            lamp: renderer.add(lamp),
            plaque: renderer.add(plaque),
            rail: renderer.add(rail),
        }
    }

    /// `who`'s controller on a phone `aspect` wide per unit high.
    pub fn toy(&self, session: &Session, signs: &Signs, who: usize, aspect: f32) -> Toy {
        let seat = &session.seats[who];
        let state = session.sim.state(who);
        let now = session.seconds;
        let upright = aspect < 1.0;
        // Held upright the two sit one above the other; sideways, one under each thumb.
        let (wide, high) = if upright {
            (10.0 * aspect * 1.75, 17.5)
        } else {
            (10.0 * aspect, 10.0)
        };
        let (dish, button, sign) = if upright {
            (
                Vec2::new(0.0, -4.4),
                Vec2::new(0.0, 3.0),
                Vec2::new(0.0, 7.2),
            )
        } else {
            let out = wide / 2.0 - 4.35;
            (
                Vec2::new(-out, -0.55),
                Vec2::new(out, -0.55),
                Vec2::new(0.0, 3.35),
            )
        };
        let own = color(who);
        let mut parts = Vec::new();
        let part = |mesh, at: Vec3, size: f32| {
            Part::new(
                mesh,
                Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::IDENTITY, at),
            )
        };
        let mut tray = part(self.tray, Vec3::ZERO, 1.0);
        tray.tint = own * 0.60;
        parts.push(tray);
        for y in [-1.0, 1.0] {
            parts.push(part(
                self.rail,
                Vec3::new(0.0, y * (high / 2.0 - 0.32), 0.08),
                1.0,
            ));
        }
        parts.push(part(self.dish, dish.extend(0.0), 1.0));
        parts.push(part(self.well, button.extend(0.0), 1.0));

        // The marble rolls as far as the push says, and really rolls.
        let push = seat.hand.0;
        let off = push * TRAVEL;
        let axis = Vec3::new(-off.y, off.x, 0.0);
        let roll = Quat::from_scaled_axis(axis / MARBLE)
            * Quat::from_euler(EulerRot::XYZ, 0.9, 0.5 + 0.10 * (now * 0.7).sin(), 0.35);
        let lift = off.length() / DISH;
        let mut at = (dish + off).extend(0.08 + MARBLE + 0.30 * lift * lift);
        let mut size = MARBLE;
        if state.falling() {
            // It drops away with the one on the course, and pops back with it.
            let gone = ease::smooth(seat.fall_age / 0.3);
            size *= 1.0 - gone * 0.96;
            at.z -= gone * MARBLE;
        } else if seat.fall_age < 1.6 {
            size *= ease::pop((seat.fall_age - 0.7) / 0.4).max(0.04);
        }

        // The dome, its lamps counting the wind-up round it.
        let wound = session.wound(who);
        let down = f32::from(seat.hand.1);
        let shake = if wound >= 1.0 {
            (now * 75.0).sin() * 0.035
        } else {
            0.0
        };
        let on = button.extend(0.24) + Vec3::X * shake;
        parts.push(part(signs.ring, on, 1.92));
        let mut cap = part(signs.cap, on - Vec3::Z * 0.34 * down + Vec3::Z * 0.10, 1.92);
        cap.tint = srgb(RED).lerp(srgb(GOLD), wound);
        cap.glow = wound * 0.55;
        parts.push(cap);
        for i in 0..LAMPS {
            let a = std::f32::consts::FRAC_PI_2 - i as f32 / LAMPS as f32 * std::f32::consts::TAU;
            let lit = wound * LAMPS as f32 > i as f32 + 0.01;
            let place = button + Vec2::from_angle(a) * 2.75;
            let mut lamp = part(self.lamp, place.extend(0.46), 1.0);
            lamp.tint = if lit { srgb(GOLD) } else { srgb(0x7A4A2A) };
            lamp.glow = if lit { 1.7 } else { 0.0 };
            parts.push(lamp);
        }
        let flat = |at: Vec3, size: f32, face: u32, back: u32| Line {
            at,
            size,
            turn: Quat::IDENTITY,
            face: srgb(face),
            back: srgb(back),
        };
        let label = if wound >= 1.0 { "LET GO!" } else { "BRAKE" };
        let size_of = |text: &str, most: f32, fit: f32| most.min(fit / signs.wide(text));
        let big = size_of(label, 1.0, 2.7);
        let top = on.z + 1.92 * 0.40 + 0.10 - 0.34 * down;
        signs.write(
            &mut parts,
            label,
            &flat(
                on.with_z(top + 0.10) - Vec3::Y * big * 0.36,
                big,
                CREAM,
                PLUM,
            ),
            |_| Stand::STILL,
        );

        // The plaque: who you are, or how it is going; it flips over when that changes.
        let (text, face) = match (&seat.word, seat.place) {
            (Some(w), _) => (w.text.clone(), if w.text == "OFF!" { RED } else { GOLD }),
            (None, Some(place)) => (
                ["1ST", "2ND", "3RD", "4TH", "5TH", "6TH", "7TH", "8TH"][place.min(7)].to_string(),
                GOLD,
            ),
            _ if state.started.is_some() => (time(state.clock()), CREAM),
            _ => (format!("PLAYER {}", who + 1), COLORS[who % 8]),
        };
        let flip = match &seat.word {
            Some(w) => (1.0 - ease::spring(w.age / 0.7)) * std::f32::consts::PI,
            None => 0.0,
        };
        let turn = Quat::from_rotation_x(flip);
        let hub = sign.extend(0.35 + 0.9 * (flip / 2.0).sin().abs());
        parts.push(Part::new(
            self.plaque,
            Mat4::from_rotation_translation(turn, hub),
        ));
        let big = size_of(&text, 1.35, 4.0);
        let mut line = flat(
            hub + turn * Vec3::new(0.0, -big * 0.36, 0.50),
            big,
            face,
            PLUM,
        );
        line.turn = turn;
        signs.write(&mut parts, &text, &line, |i| {
            let hop = seat.word.as_ref().map_or(1.0, |w| {
                ease::spring((w.age - 0.15 - i as f32 * 0.03) / 0.5)
            });
            Stand {
                size: hop.max(0.05),
                ..Stand::STILL
            }
        });
        if let Some(w) = seat
            .word
            .as_ref()
            .filter(|w| w.text != "OFF!" && w.text.len() > 1)
        {
            let tints = [GOLD, RED, CREAM, COLORS[who % 8]];
            signs::stars(
                signs,
                &mut parts,
                hub + Vec3::Z * 0.8,
                3.0,
                w.age - 0.2,
                Quat::IDENTITY,
                &tints,
            );
        }

        // Nearly straight down, a little from the near edge, so everything has a side to it.
        let fov_y = 0.42f32;
        let away = Vec3::new(0.0, -0.17, 1.0).normalize();
        let far = high / 2.0 / (fov_y / 2.0).tan();
        Toy {
            camera: Camera {
                eye: away * far,
                target: Vec3::ZERO,
                fov_y,
                near: far * 0.3,
                far: far * 2.0,
            },
            sun_direction: Vec3::new(-0.62, 0.62, 1.0),
            sun: Vec3::new(1.04, 0.95, 0.82),
            sky: Vec3::new(0.46, 0.46, 0.49),
            background: own * 0.75,
            floor: -1.0,
            fade: (-5.0, -6.0),
            focus: Vec3::ZERO,
            reach: wide.max(high) * 0.62,
            parts,
            balls: vec![Ball {
                at,
                turn: roll,
                r: size,
                color: own,
                glow: wound * 0.35,
                pattern: (who % 4) as f32,
                ground: (Vec3::Z * 0.1, Vec3::Z),
            }],
            overlay: None,
        }
    }
}
