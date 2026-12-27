//! What a frame of a session has for the ear and the hand, and the words that come up over a
//! picture. `told` makes them of what happens; the page and the phones play them.

use crate::course::Map;
use crate::mode::Mode;
use crate::run::Session;
use crate::sim::Ground;

/// What should be heard this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    /// How fast the marble is rolling on the ground, 0 to 1.
    pub roll: f32,
    /// And on what.
    pub on: Ground,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// How hard, 0 to 1.
    Knock(f32),
    Burst(f32),
    Fell,
    /// The fuse's beat: how near its end is, 0 to 1.
    Tick(f32),
    Checkpoint,
    Finish,
    /// A gremlin's bell.
    Bell,
}

impl Hit {
    /// How hard it is felt, 0 to 1.
    pub(crate) fn hard(self) -> f32 {
        match self {
            Hit::Knock(hard) => 0.15 + 0.65 * hard,
            Hit::Burst(share) => 0.2 + 0.3 * share,
            Hit::Tick(near) => 0.15 + 0.35 * near,
            Hit::Checkpoint | Hit::Bell => 0.6,
            Hit::Fell | Hit::Finish => 1.0,
        }
    }
}

impl Session {
    /// Whose tune plays now, if any does.
    pub fn tune(&self) -> Option<Map> {
        let map = match self.mode {
            Mode::Knockout | Mode::Fuse => Map::Flipper,
            Mode::Paint => Map::Jelly,
            Mode::Team(_) => Map::Tin,
            other => other.map(),
        };
        (self.music == Some(true)).then_some(map)
    }
}

/// A word over the course.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Seconds it has been up, and will be.
    pub age: f32,
    pub life: f32,
}

impl Word {
    pub(crate) fn new(text: &str, life: f32) -> Option<Word> {
        Some(Word {
            text: text.to_string(),
            age: 0.0,
            life,
        })
    }
}
