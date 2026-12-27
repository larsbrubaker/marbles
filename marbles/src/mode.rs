//! Every game there is, a race on each course and the rest: what each is called, and its number.

use crate::course::{Course, Map};
use crate::hill::{self, Hill};
use crate::levels;
use crate::pitch::Contest;

/// What is being played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Down a course, against the clock or each other.
    Race(Map),
    /// Down one of the long levels (`levels`), by its number from 0.
    Level(u16),
    /// Shoving each other off an arena that falls away (`knockout`).
    Knockout,
    /// Hot potato in the same arena, which stays (`fuse`).
    Fuse,
    /// Everyone for themselves on a floor to paint (`paint`).
    Paint,
    /// Down one of its own courses on one cord (`tether`), by its number from 0.
    Tether(u16),
    /// Pushing one enormous ball up a hill together (`climb`), by its number from 0.
    Big(u16),
    /// Two teams on a pitch (`teams`).
    Team(Contest),
}

impl Default for Mode {
    fn default() -> Mode {
        Mode::Race(Map::Timber)
    }
}

impl Mode {
    /// Every one but the levels, in the order they are offered: also what a mode's number means
    /// on the wire, where the levels follow.
    pub const ALL: [Mode; 13] = [
        Mode::Race(Map::Timber),
        Mode::Knockout,
        Mode::Fuse,
        Mode::Team(Contest::Heist),
        Mode::Team(Contest::Football),
        Mode::Paint,
        Mode::Tether(0),
        Mode::Big(0),
        Mode::Race(Map::Tin),
        Mode::Race(Map::Flipper),
        Mode::Race(Map::Glass),
        Mode::Race(Map::Jelly),
        Mode::Race(Map::Magnet),
    ];

    /// What its times and its ghost are kept as. A level whose roads have changed is another
    /// course: what was kept of the old one is of no use on it.
    pub fn kept_as(self) -> String {
        match self {
            Mode::Level(n) if levels::DEALT_AGAIN.contains(&usize::from(n)) => {
                format!("{} 2", self.name())
            }
            _ => self.name().to_string(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Race(map) => map.name(),
            Mode::Level(n) => &levels::get(n.into()).name,
            Mode::Tether(n) => &levels::tied(n.into()).name,
            Mode::Big(n) => hill::get(n.into()).name,
            Mode::Knockout => "KNOCKOUT",
            Mode::Fuse => "SHORT FUSE",
            Mode::Paint => "WET PAINT",
            Mode::Team(Contest::Heist) => "CORE HEIST",
            Mode::Team(_) => "FOOTBALL",
        }
    }

    /// What it is, in a line.
    pub fn rule(self) -> &'static str {
        match self {
            Mode::Race(_) | Mode::Level(_) => self.map().rule(),
            Mode::Tether(_) => "One cord. Cross together",
            Mode::Big(_) => "Push it up the hill together",
            Mode::Knockout => "Shove everyone else off",
            Mode::Fuse => "Lit? Touch someone, quick",
            Mode::Paint => "Cover the most floor",
            Mode::Team(Contest::Heist) => "Teams: drag their core home",
            Mode::Team(_) => "Teams: the big ball in their net",
        }
    }

    /// The colour its tile goes by.
    pub fn tint(self) -> u32 {
        match self {
            Mode::Race(_) | Mode::Level(_) => self.map().course_tint(),
            Mode::Tether(_) => 0x2F7DD1,
            Mode::Big(_) => 0x12908A,
            Mode::Knockout => 0xD9302B,
            Mode::Fuse => 0xE8590C,
            Mode::Paint => 0x8E44C9,
            Mode::Team(Contest::Heist) => 0xE08A12,
            Mode::Team(_) => 0x35A544,
        }
    }

    pub fn number(self) -> usize {
        match self {
            Mode::Level(n) => Mode::ALL.len() + usize::from(n),
            Mode::Tether(n) if n > 0 => Mode::ALL.len() + levels::many() + usize::from(n) - 1,
            Mode::Big(n) if n > 0 => {
                let before = Mode::ALL.len() + levels::many() + levels::many_tied() - 1;
                before + usize::from(n) - 1
            }
            _ => Mode::ALL.iter().position(|m| *m == self).unwrap_or(0),
        }
    }

    /// The one with this number, if there is one.
    pub fn of(number: usize) -> Option<Mode> {
        let level = || {
            let n = number - Mode::ALL.len();
            let tied = || {
                let n = n - levels::many() + 1;
                let big = || {
                    let n = n - levels::many_tied() + 1;
                    (n < hill::many()).then_some(Mode::Big(n as u16))
                };
                match n < levels::many_tied() {
                    true => Some(Mode::Tether(n as u16)),
                    false => big(),
                }
            };
            match n < levels::many() {
                true => Some(Mode::Level(n as u16)),
                false => tied(),
            }
        };
        Mode::ALL.get(number).copied().or_else(level)
    }

    /// The level after this one, if this is a level and there is one.
    pub fn next_level(self) -> Option<Mode> {
        match self {
            Mode::Level(n) => (usize::from(n) + 1 < levels::many()).then_some(Mode::Level(n + 1)),
            Mode::Tether(n) => {
                (usize::from(n) + 1 < levels::many_tied()).then_some(Mode::Tether(n + 1))
            }
            Mode::Big(n) => (usize::from(n) + 1 < hill::many()).then_some(Mode::Big(n + 1)),
            _ => None,
        }
    }

    /// Whether everyone is on one side: there is a time, and nobody comes first.
    pub fn is_together(self) -> bool {
        matches!(self, Mode::Tether(_) | Mode::Big(_))
    }

    pub fn is_race(self) -> bool {
        matches!(self, Mode::Race(_) | Mode::Level(_))
    }

    /// Whether it is on the arena's floor.
    pub fn is_arena(self) -> bool {
        matches!(self, Mode::Knockout | Mode::Fuse)
    }

    /// What two teams play in it, if they do.
    pub fn contest(self) -> Option<Contest> {
        match self {
            Mode::Team(contest) => Some(contest),
            _ => None,
        }
    }

    /// What the pitch it is on is laid out for, if it is on one.
    pub fn pitch(self) -> Option<Contest> {
        match self {
            Mode::Paint => Some(Contest::Paint),
            _ => self.contest(),
        }
    }

    /// The course it is on, unless it is in an arena.
    pub fn course(self) -> Option<&'static Course> {
        match self {
            Mode::Race(map) => Some(map.course()),
            Mode::Level(n) => Some(&levels::get(n.into()).course),
            Mode::Tether(n) => Some(&levels::tied(n.into()).course),
            Mode::Big(n) => Some(&hill::get(n.into()).course),
            Mode::Knockout | Mode::Fuse | Mode::Paint | Mode::Team(_) => None,
        }
    }

    /// The hill it is on, if it is on one.
    pub fn hill(self) -> Option<&'static Hill> {
        match self {
            Mode::Big(n) => Some(hill::get(n.into())),
            _ => None,
        }
    }

    /// The world it is in; the first for one that is in none.
    pub fn map(self) -> Map {
        match self {
            Mode::Race(map) => map,
            Mode::Level(n) => levels::get(n.into()).course.map,
            Mode::Tether(n) => levels::tied(n.into()).course.map,
            Mode::Big(n) => hill::get(n.into()).course.map,
            Mode::Knockout | Mode::Fuse | Mode::Paint | Mode::Team(_) => Map::Timber,
        }
    }
}
