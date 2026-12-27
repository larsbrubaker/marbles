//! Every game there is, a race on each course and the rest: what each is called, and its number.

use crate::course::{Course, Map};
use crate::levels;

/// What is being played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Down a course, against the clock or each other.
    Race(Map),
    /// Down one of the long levels (`levels`), by its number from 0.
    Level(u16),
    /// Shoving each other off an arena that falls away (`knockout`).
    Knockout,
}

impl Default for Mode {
    fn default() -> Mode {
        Mode::Race(Map::Timber)
    }
}

impl Mode {
    /// Every one but the levels, in the order they are offered: also what a mode's number means
    /// on the wire, where the levels follow.
    pub const ALL: [Mode; 6] = [
        Mode::Race(Map::Timber),
        Mode::Knockout,
        Mode::Race(Map::Tin),
        Mode::Race(Map::Flipper),
        Mode::Race(Map::Glass),
        Mode::Race(Map::Jelly),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Race(map) => map.name(),
            Mode::Level(n) => &levels::get(n.into()).name,
            Mode::Knockout => "KNOCKOUT",
        }
    }

    /// What it is, in a line.
    pub fn rule(self) -> &'static str {
        match self {
            Mode::Race(_) | Mode::Level(_) => self.map().rule(),
            Mode::Knockout => "Shove everyone else off",
        }
    }

    /// The colour its tile goes by.
    pub fn tint(self) -> u32 {
        match self {
            Mode::Race(_) | Mode::Level(_) => self.map().course_tint(),
            Mode::Knockout => 0xD9302B,
        }
    }

    pub fn number(self) -> usize {
        match self {
            Mode::Level(n) => Mode::ALL.len() + usize::from(n),
            _ => Mode::ALL.iter().position(|m| *m == self).unwrap_or(0),
        }
    }

    /// The one with this number, if there is one.
    pub fn of(number: usize) -> Option<Mode> {
        let level = || {
            let n = number - Mode::ALL.len();
            (n < levels::many()).then_some(Mode::Level(n as u16))
        };
        Mode::ALL.get(number).copied().or_else(level)
    }

    /// The level after this one, if this is a level and there is one.
    pub fn next_level(self) -> Option<Mode> {
        match self {
            Mode::Level(_) => Mode::of(self.number() + 1),
            _ => None,
        }
    }

    pub fn is_race(self) -> bool {
        self != Mode::Knockout
    }

    /// The course it is on, unless it is in an arena.
    pub fn course(self) -> Option<&'static Course> {
        match self {
            Mode::Race(map) => Some(map.course()),
            Mode::Level(n) => Some(&levels::get(n.into()).course),
            Mode::Knockout => None,
        }
    }

    /// The world it is in; the first for one that is in none.
    pub fn map(self) -> Map {
        match self {
            Mode::Race(map) => map,
            Mode::Level(n) => levels::get(n.into()).course.map,
            Mode::Knockout => Map::Timber,
        }
    }
}
