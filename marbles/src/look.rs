//! The picture of a game: a toy-box course of maple, lacquered blocks and brass over a coral
//! floor, with glass marbles (gfg-toy draws it). `Set` has the meshes, made as they are wanted
//! (`course_look`, `arena_look`, `pad`); `toy` is one player's view of a frame. The camera never turns: it looks from one corner, so a
//! direction on the screen is always the same direction on the course.

use agg_gui::text::Font;
use gfg_scene::{srgb, Camera};
use gfg_toy::{Ball, Material, Toy, ToyRenderer};
use glam::{Vec2, Vec3};

use crate::arena_look::{self, ArenaSet};
use crate::course::MARBLE_R;
use crate::course_look::CourseSet;
use crate::hud;
use crate::mode::Mode;
use crate::pad::Pad;
use crate::run::Session;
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

pub(crate) const MAPLE: u32 = 0xE8B68C;
pub(crate) const RED: u32 = 0xD9302B;
pub(crate) const YELLOW: u32 = 0xF7B512;
pub(crate) const TEAL: u32 = 0x118C86;
pub(crate) const BRASS: u32 = 0xDDAE58;
pub(crate) const ROPE: u32 = 0xD9B27C;
const CORAL: u32 = 0xF4574B;

pub(crate) fn wood() -> (Material, Vec3) {
    (Material::Wood, srgb(MAPLE))
}

pub(crate) fn paint(c: u32) -> (Material, Vec3) {
    (Material::Lacquer, srgb(c))
}

pub(crate) fn brass() -> (Material, Vec3) {
    (Material::Metal, srgb(BRASS))
}

/// The meshes. Lettering is always here; the place being played in, and a phone's controller, are
/// made when they are first wanted and the place is let go when another takes over, so a page
/// starts, and stays, with only what it shows.
pub struct Set {
    pub signs: Signs,
    /// What a controller is drawn with, once one has been.
    pub held: Option<Pad>,
    place: Option<Place>,
}

enum Place {
    Course(CourseSet),
    Arena(ArenaSet),
}

impl Set {
    /// Has the controller ready.
    pub fn hold(&mut self, renderer: &mut ToyRenderer) {
        self.held.get_or_insert_with(|| Pad::new(renderer));
    }

    /// Has the place `mode` is played in ready, and only that one.
    pub fn go_to(&mut self, mode: Mode, renderer: &mut ToyRenderer) {
        let here = match (&self.place, mode) {
            (Some(Place::Course(c)), Mode::Race(map)) => c.map == map,
            (Some(Place::Arena(_)), Mode::Knockout) => true,
            _ => false,
        };
        if here {
            return;
        }
        let old = match self.place.take() {
            Some(Place::Course(c)) => c.meshes(),
            Some(Place::Arena(a)) => a.meshes(),
            None => Vec::new(),
        };
        old.into_iter().for_each(|m| renderer.remove(m));
        self.place = Some(match mode {
            Mode::Race(map) => Place::Course(CourseSet::new(map, renderer)),
            Mode::Knockout => Place::Arena(ArenaSet::new(renderer)),
        });
    }

    /// The arena, while that is the place.
    pub(crate) fn arena(&self) -> Option<&ArenaSet> {
        match &self.place {
            Some(Place::Arena(a)) => Some(a),
            _ => None,
        }
    }
}

/// The lettering, which every screen has.
pub fn build(renderer: &mut ToyRenderer, font: &Font) -> Set {
    Set {
        signs: Signs::new(renderer, font),
        held: None,
        place: None,
    }
}

/// A frame of `session` as player `who` sees it on `size` pixels; `alone` when the whole screen
/// is theirs.
pub fn toy(session: &Session, set: &Set, who: usize, size: Vec2, alone: bool) -> Toy {
    let dim = 1.0 - hud::dim(session) * f32::from(alone);
    let mut toy = match session.mode {
        Mode::Race(_) => scene(session, set, session.seats[who].focus, size, dim),
        Mode::Knockout => arena_look::toy(session, set, size, Vec2::ZERO, dim),
    };
    toy.overlay =
        (session.eye.is_none()).then(|| signs::over(session, &set.signs, who, size, alone));
    toy
}

/// The whole course at once, and everyone on it: for a part of a split screen nobody plays in.
pub fn overview(session: &Session, set: &Set, size: Vec2) -> Toy {
    let course = session.mode.map().course();
    let (low, high) = (course.checkpoints)
        .iter()
        .map(|c| c.at)
        .chain([course.ring])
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
    let time = session.sim.state(0).tick as f32 / 60.0;
    let map = session.mode.map();
    let parts = match &set.place {
        Some(Place::Course(c)) => {
            let mut parts = c.parts(session, time);
            for spark in &session.sparks {
                arena_look::burst(&mut parts, set.signs.star, spark);
            }
            parts
        }
        _ => Vec::new(),
    };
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
        background: srgb(map.course().look.back) * dim,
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
    fn only_the_place_being_played_in_is_held() {
        let font = Font::from_slice(crate::view::FONT).expect("the game's font");
        let mut renderer = ToyRenderer::new();
        let from = std::time::Instant::now();
        let mut set = build(&mut renderer, &font);
        let letters = renderer.mesh_bytes();
        let mut most = 0;
        let mut all = letters;
        let mut first = 0;
        for mode in Mode::ALL {
            set.go_to(mode, &mut renderer);
            let held = renderer.mesh_bytes();
            println!("{}: {} KB", mode.name(), (held - letters) / 1024);
            most = most.max(held);
            all += held - letters;
            if first == 0 {
                first = held;
                println!("ready in {:.1} ms", from.elapsed().as_secs_f32() * 1e3);
            }
        }
        println!("letters {} KB, all {} KB", letters / 1024, all / 1024);
        assert!(most < all / 2, "{most} held of {all}");
        // Back where it began, nothing is left behind.
        set.go_to(Mode::ALL[0], &mut renderer);
        assert_eq!(renderer.mesh_bytes(), first);
    }
}
