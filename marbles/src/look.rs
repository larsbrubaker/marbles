//! The picture of a game: a toy-box course of maple, lacquered blocks and brass over a coral
//! floor, with glass marbles (gfg-toy draws it). `Set` has the meshes, made as they are wanted
//! (`course_look`, `arena_look`, `pad`); `toy` is one player's view of a frame. The camera never turns: it looks from one corner, so a
//! direction on the screen is always the same direction on the course.

use agg_gui::text::Font;
use gfg_scene::{srgb, Camera};
use gfg_toy::{Ball, Material, Toy, ToyRenderer};
use glam::{Vec2, Vec3};

use crate::arena_look::{self, ArenaSet};
use crate::climb_look::{self, HillSet};
use crate::course::{Map, MARBLE_R};
use crate::course_set::CourseSet;
use crate::hud;
use crate::mode::Mode;
use crate::pack;
use crate::pad::Pad;
use crate::pitch_look::{self, PitchSet};
use crate::run::{Session, Stage};
use crate::signs::{self, Signs};
use crate::together;

/// From what the camera looks at toward its eye.
pub(crate) const FROM: Vec3 = Vec3::new(-1.0, -1.0, 1.15);
const DISTANCE: f32 = 12.5;
pub(crate) const FOV: f32 = 32.0;
/// At least this much of the course either side of the marble, metres, on an upright phone too.
const HALF_WIDTH: f32 = 3.6;
/// The coral floor, below anywhere a marble falls before it is put back.
pub(crate) const FLOOR: f32 = -3.0;
/// The furthest below what is looked at that it is ever seen.
const DEEP: f32 = 11.0;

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
    /// A hill of The Big One, and what moves on it.
    Hill(CourseSet, HillSet),
    Arena(ArenaSet),
    Pitch(PitchSet),
}

impl Set {
    /// Has the controller ready.
    pub fn hold(&mut self, renderer: &mut ToyRenderer) {
        self.held.get_or_insert_with(|| Pad::new(renderer));
    }

    /// Has the place `session` is played in ready, as much of it as anyone is near, and only that.
    pub fn go_to(&mut self, session: &Session, renderer: &mut ToyRenderer) {
        let near = || {
            let seats = session.seats.iter().map(|s| s.focus);
            let eye = session.eye.map(|e| e.target);
            // A lobby looks at the start, wherever people have rolled to.
            let lobby = session.stage == Stage::Lobby;
            let start = lobby.then(|| session.sim.start(0, 1));
            seats.chain(eye).chain(start)
        };
        let here = match (&mut self.place, session.mode.course()) {
            (Some(Place::Course(c) | Place::Hill(c, _)), Some(course)) if c.is(course) => {
                c.stream(near(), renderer);
                true
            }
            (Some(Place::Arena(_)), None) => session.mode.is_arena(),
            (Some(Place::Pitch(p)), None) => session.mode.pitch() == Some(p.contest),
            _ => false,
        };
        if here {
            return;
        }
        let old = match self.place.take() {
            Some(Place::Course(c)) => c.meshes(),
            Some(Place::Hill(c, h)) => c.meshes().into_iter().chain(h.meshes()).collect(),
            Some(Place::Arena(a)) => a.meshes(),
            Some(Place::Pitch(p)) => p.meshes(),
            None => Vec::new(),
        };
        old.into_iter().for_each(|m| renderer.remove(m));
        self.place = Some(match session.mode.course() {
            Some(course) => {
                let hill = session.mode.hill();
                let mut set = CourseSet::new(course, hill.is_none(), renderer);
                set.stream(near(), renderer);
                match hill {
                    Some(hill) => Place::Hill(set, HillSet::new(hill, renderer)),
                    None => Place::Course(set),
                }
            }
            None => match session.mode.pitch() {
                Some(contest) => Place::Pitch(PitchSet::new(contest, renderer)),
                None => Place::Arena(ArenaSet::new(renderer)),
            },
        });
    }

    /// The pitch, while that is the place.
    pub(crate) fn pitch(&self) -> Option<&PitchSet> {
        match &self.place {
            Some(Place::Pitch(p)) => Some(p),
            _ => None,
        }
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
        _ if session.is_pack() => pack::toy(session, set, size, Vec2::ZERO, dim),
        Mode::Race(_) | Mode::Level(_) => scene(session, set, session.seats[who].focus, size, dim),
        _ => shared(session, set, size, Vec2::ZERO, dim),
    };
    toy.overlay =
        (session.eye.is_none()).then(|| signs::over(session, &set.signs, who, size, alone));
    toy
}

/// The one picture of a game everyone shares: its floor moved `aside` on the screen, in shares of
/// its own reach.
pub fn shared(session: &Session, set: &Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    match session.mode {
        Mode::Big(_) => climb_look::toy(session, set, size, aside, dim),
        Mode::Tether(_) => together::toy(session, set, size, aside, dim),
        Mode::Team(_) | Mode::Paint => pitch_look::toy(session, set, size, aside, dim),
        _ => arena_look::toy(session, set, size, aside, dim),
    }
}

/// The whole course at once, and everyone on it, or of a long level what is round whoever leads:
/// for a part of a split screen nobody plays in.
pub fn overview(session: &Session, set: &Set, size: Vec2) -> Toy {
    let course = session.mode.course().unwrap_or(Map::Timber.course());
    let (low, high) = (course.checkpoints)
        .iter()
        .map(|c| c.at)
        .chain([course.ring])
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
    let checkpoint = |i: &usize| session.sim.state(*i).checkpoint;
    let leader = (0..session.seats.len()).max_by_key(checkpoint);
    let middle = match (session.mode, leader) {
        (Mode::Level(_), Some(i)) => session.seats[i].focus,
        _ => (low + high) / 2.0,
    };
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
        Some(Place::Course(c) | Place::Hill(c, _)) => {
            let mut parts = c.parts(session, time);
            if let Some(Place::Hill(_, h)) = &set.place {
                h.parts(session, &mut parts);
            }
            for spark in &session.sparks {
                arena_look::burst(&mut parts, set.signs.star, spark);
            }
            parts
        }
        _ => Vec::new(),
    };
    let camera = session.eye.unwrap_or_else(|| camera(focus, aspect));
    let wide =
        (camera.eye.distance(camera.target) * (camera.fov_y / 2.0).tan() * aspect.max(1.0) * 1.9)
            .clamp(11.0, 26.0);
    // A long level starts high over the floor it ends on. The floor comes up to be seen under it,
    // as far down as a short course's is, and sinks with the marble.
    let floor = FLOOR.max(camera.target.z - DEEP);
    let balls = (0..session.seats.len())
        .map(|i| ball_over(session, i, floor))
        .chain(session.ghost_ball(floor))
        .collect();
    Toy {
        camera,
        focus: camera.target,
        reach: wide,
        parts,
        balls,
        background: srgb(map.course().look.back) * dim,
        floor,
        fade: (floor + 4.5, floor + 0.4),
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
        fade: (FLOOR + 4.5, FLOOR + 0.4),
        focus: Vec3::ZERO,
        reach: 11.0,
        parts: Vec::new(),
        balls: Vec::new(),
        overlay: None,
    }
}

/// A player's marble.
pub(crate) fn ball(session: &Session, i: usize) -> Ball {
    ball_over(session, i, FLOOR)
}

/// The same where the floor is at this height.
fn ball_over(session: &Session, i: usize, floor: f32) -> Ball {
    let pose = session.marble(i);
    // Over a drop, what is under the glass is the floor.
    let steel = session.sim.held(i).map(|h| (h.at, h.up));
    let ground = steel.or_else(|| session.sim.below(pose.at));
    let wound = session.wound(i);
    Ball {
        at: pose.at,
        turn: pose.turn,
        r: MARBLE_R,
        color: color(session.seats[i].color),
        glow: wound * wound * 0.8,
        pattern: session.seats[i].color as f32,
        ground: ground.unwrap_or((pose.at.with_z(floor), Vec3::Z)),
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
        let mut session = Session::new();
        for mode in Mode::ALL {
            session.act(crate::run::Action::Mode(mode));
            set.go_to(&session, &mut renderer);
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
        session.act(crate::run::Action::Mode(Mode::ALL[0]));
        set.go_to(&session, &mut renderer);
        assert_eq!(renderer.mesh_bytes(), first);
    }
}
