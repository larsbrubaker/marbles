//! Every game there is, a race on each course and the rest: what each is called, and its number.

use crate::course::Map;

/// What is being played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Down a course, against the clock or each other.
    Race(Map),
    /// Shoving each other off an arena that falls away (`knockout`).
    Knockout,
}

impl Default for Mode {
    fn default() -> Mode {
        Mode::Race(Map::Timber)
    }
}

impl Mode {
    /// Every one, in the order they are offered: also what a mode's number means on the wire.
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
            Mode::Knockout => "KNOCKOUT",
        }
    }

    /// What it is, in a line.
    pub fn rule(self) -> &'static str {
        match self {
            Mode::Race(map) => map.rule(),
            Mode::Knockout => "Shove everyone else off",
        }
    }

    /// The colour its tile goes by.
    pub fn tint(self) -> u32 {
        match self {
            Mode::Race(map) => map.course_tint(),
            Mode::Knockout => 0xD9302B,
        }
    }

    pub fn number(self) -> usize {
        Mode::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    pub fn is_race(self) -> bool {
        matches!(self, Mode::Race(_))
    }

    /// The course it is on; the first for one that is on none.
    pub fn map(self) -> Map {
        match self {
            Mode::Race(map) => map,
            Mode::Knockout => Map::Timber,
        }
    }
}
