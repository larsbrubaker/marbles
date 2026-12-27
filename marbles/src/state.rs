//! What a tick takes and tells: a player's `Command`, what the game knows of each marble beyond
//! the physics, and what happened. `sim` runs on these.

use glam::{Quat, Vec2, Vec3};

use crate::gremlin::{Gremlin, Trick};
use crate::power::Power;
use crate::sim::BACK_AFTER;

/// What a player's hands say in one tick: three bytes, so a run is small to record and to send.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Command {
    /// The push along the world's x and y, -127 to 127; together no longer than 127.
    pub push: [i8; 2],
    pub button: bool,
}

impl Command {
    /// A push in the world's axes, of length up to 1.
    pub fn new(push: Vec2, button: bool) -> Command {
        let v = if push.is_finite() {
            push.clamp_length_max(1.0) * 127.0
        } else {
            Vec2::ZERO
        };
        Command {
            push: [v.x as i8, v.y as i8],
            button,
        }
    }

    pub(crate) fn vector(self) -> Vec2 {
        Vec2::new(f32::from(self.push[0]), f32::from(self.push[1])) / 127.0
    }
}

/// What a marble rolls on, to the ear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    #[default]
    Wood,
    /// It rattles.
    Tin,
    /// It sings.
    Glass,
}

/// Something worth a sound or a word on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The marble hit something at this speed, m/s.
    Knock(f32),
    /// A burst, 0 to 1 of a full one.
    Burst(f32),
    Fell,
    /// Put back at a checkpoint.
    Back,
    Checkpoint(usize),
    Finish,
    /// A bumper threw it: where that stands.
    Bumped(Vec3),
    /// Jelly threw it up.
    Bounced,
    /// It met another marble in an arena: where, and at what speed.
    Met(Vec3, f32),
    /// Out of the round, and who knocked it off, if anyone had touched it lately.
    Out(Option<usize>),
    /// A player who is out played this trick, here.
    Trick(Trick, Vec3),
    /// It took a token, and is made of this now.
    Took(Power),
    /// It has the burning fuse now.
    Lit,
    /// The fuse went off on it, here.
    Boom(Vec3),
    /// Its team scored, and whether that was its own doing.
    Goal(bool),
    /// It has hold of the other team's core.
    Grabbed,
    /// Its hold broke: here.
    Snapped(Vec3),
    /// It put its own team's core back.
    Returned,
    /// It was left behind, and a bubble has it (`pack`).
    Lifted,
    /// It rolled on the button here, and a drawbridge is coming down.
    Opened(Vec3),
    /// The big ball is on a rest, here, and will not roll back past it.
    Held(Vec3),
    /// The big ball is in its cradle.
    Cradled(Vec3),
    /// Something was sent rolling down at the big ball from here, or has gone, here.
    Sent(Vec3),
    Gone(Vec3),
}

/// What the game knows beyond the physics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// Ticks run.
    pub tick: u32,
    /// The tick of the first push, from which the run is timed.
    pub started: Option<u32>,
    pub finished: Option<u32>,
    pub checkpoint: usize,
    pub falls: u32,
    /// Ticks the button has been held on the ground.
    pub wind: u32,
    pub grounded: bool,
    /// The tick the marble fell, while it is off.
    pub(crate) fell_at: Option<u32>,
    /// Out of an arena's round, for good.
    pub out: bool,
    /// Who touched it last in an arena, and when; and when it last burst.
    pub(crate) touched: Option<(usize, u32)>,
    pub(crate) burst: Option<u32>,
    /// What it is made of in place of glass, and until which tick (`power`).
    pub(crate) power: Option<(Power, u32)>,
    /// The tick a bubble took it, while it is in one.
    pub(crate) bubble: Option<u32>,
    /// What its player steers once it is out of sight.
    pub(crate) gremlin: Option<Gremlin>,
}

impl State {
    /// Ticks on the run's clock.
    pub fn clock(&self) -> u32 {
        self.started
            .map_or(0, |s| self.finished.unwrap_or(self.tick) - s)
    }

    pub fn falling(&self) -> bool {
        self.fell_at.is_some()
    }

    /// Out and fallen out of sight, or in a bubble: nothing touches it.
    pub fn gone(&self) -> bool {
        self.bubble.is_some()
            || self.out && self.fell_at.is_some_and(|at| self.tick - at >= BACK_AFTER)
    }
}

/// A place and a turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Vec3,
    pub turn: Quat,
}

impl Pose {
    /// `t` of the way (0 to 1) from this pose to `to`.
    pub fn toward(self, to: Pose, t: f32) -> Pose {
        Pose {
            at: self.at.lerp(to.at, t),
            turn: self.turn.slerp(to.turn, t),
        }
    }
}
