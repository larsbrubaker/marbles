//! What the big screen and a phone tell each other, in a few bytes each: the hands one way, how
//! that player's marble is doing the other. gfg-pad carries them. A desktop game and the site's
//! page can be of different days, so the game says which `VERSION` of this it speaks.

use glam::Vec2;

use crate::gremlin::Trick;
use crate::mode::Mode;
use crate::run::{Hit, Stage};

/// Goes up whenever a message changes its meaning, and with every game or level added: a phone
/// has to know them all by number.
pub const VERSION: u8 = 9;

/// The words that come up over a player's course, by their number on the wire.
const WORDS: [&str; 20] = [
    "3",
    "2",
    "1",
    "GO!",
    "OFF!",
    "CHECKPOINT",
    "FINISH!",
    "KNOCKOUT!",
    "WINNER!",
    "STEEL!",
    "RUBBER!",
    "GHOST!",
    "MAGNET!",
    "GOAL!",
    "SAVED!",
    "BRING IT HOME!",
    "HOT!",
    "BOOM!",
    "CATCH UP!",
    "10 SECONDS",
];

/// A phone to the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToGame {
    /// The push as a screen shows it (x right, y up, no longer than 1), the button, and which run
    /// (`Face::run`) it is for: one still on its way when a new run begins is not for that one.
    Hand(Vec2, bool, u8),
    /// Start the race, or the next one.
    Go,
    /// Play this one instead.
    Mode(Mode),
    /// On to the level after this one.
    Next,
    /// Begin a party night.
    Night,
}

/// The game to one phone.
#[derive(Clone, Debug, PartialEq)]
pub enum ToPad {
    Face(Face),
    Word(&'static str),
    Hit(Hit),
}

/// How a phone's player is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub stage: Stage,
    pub mode: Mode,
    /// Whether they have a marble in this race; one who came late waits for the next.
    pub playing: bool,
    /// Whether this phone may start a game though one is on: that one is theirs alone, or its
    /// players have all gone.
    pub free: bool,
    /// The trick their gremlin holds, once they are out; `wound` is then how rested it is.
    pub trick: Option<Trick>,
    /// Counts the runs begun, so a phone levels its tilt for each.
    pub run: u8,
    /// Their team, in a game with two.
    pub team: Option<usize>,
    /// Their points, in a match of Knockout.
    pub score: Option<u32>,
    /// Which came in it finished, from 0.
    pub place: Option<usize>,
    /// How far a burst is wound up, 0 to 1, in twelfths: a lamp each.
    pub wound: f32,
    pub falling: bool,
    /// Whether the clock is running.
    pub running: bool,
    /// Ticks.
    pub clock: u32,
    /// Whether there are enough here for a party night.
    pub crowd: bool,
    /// How a party night is for them, while one is on.
    pub night: Option<Tonight>,
}

/// A phone's part in a party night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tonight {
    /// The night runs itself; there is nothing to press.
    Wait,
    /// The next round is theirs to pick.
    Pick([Mode; 3]),
}

impl Default for Face {
    fn default() -> Face {
        Face {
            stage: Stage::Lobby,
            mode: Mode::default(),
            playing: false,
            free: false,
            trick: None,
            run: 0,
            team: None,
            score: None,
            place: None,
            wound: 0.0,
            falling: false,
            running: false,
            clock: 0,
            crowd: false,
            night: None,
        }
    }
}

pub fn word(text: &str) -> Option<&'static str> {
    WORDS.into_iter().find(|w| *w == text)
}

impl ToGame {
    pub fn bytes(self) -> Vec<u8> {
        match self {
            ToGame::Hand(push, button, run) => {
                let axis = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
                vec![0, axis(push.x), axis(push.y), u8::from(button), run]
            }
            ToGame::Go => vec![1],
            ToGame::Next => vec![3],
            ToGame::Night => vec![4],
            ToGame::Mode(m) => {
                let [low, high] = (m.number() as u16).to_le_bytes();
                vec![2, low, high]
            }
        }
    }

    pub fn read(bytes: &[u8]) -> Option<ToGame> {
        match *bytes {
            [0, x, y, button @ (0 | 1), run] => {
                let axis = |v: u8| f32::from(v as i8) / 127.0;
                let push = Vec2::new(axis(x), axis(y)).clamp_length_max(1.0);
                Some(ToGame::Hand(push, button == 1, run))
            }
            [1] => Some(ToGame::Go),
            [3] => Some(ToGame::Next),
            [4] => Some(ToGame::Night),
            [2, low, high] => Mode::of(u16::from_le_bytes([low, high]).into()).map(ToGame::Mode),
            _ => None,
        }
    }
}

impl ToPad {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            ToPad::Face(f) => {
                let mut out = vec![
                    0,
                    VERSION,
                    match f.stage {
                        Stage::Choose | Stage::Lobby => 0,
                        Stage::Play => 1,
                        Stage::Done => 2,
                    },
                    u8::from(f.playing)
                        | u8::from(f.falling) << 1
                        | u8::from(f.running) << 2
                        | u8::from(f.free) << 3
                        | f.team.map_or(0, |t| 1 + t as u8) << 4
                        | u8::from(f.crowd) << 6
                        | u8::from(f.night.is_some()) << 7,
                    f.place.map_or(255, |p| p.min(254) as u8),
                    (f.wound * 12.0) as u8,
                    f.score.map_or(255, |p| p.min(254) as u8),
                    f.run,
                    f.trick.map_or(255, |t| t as u8),
                ];
                out.extend((f.mode.number() as u16).to_le_bytes());
                out.extend(f.clock.to_le_bytes());
                out.extend(match f.night {
                    Some(Tonight::Pick(offer)) => offer.map(|m| m.number() as u8),
                    _ => [255; 3],
                });
                out
            }
            ToPad::Word(w) => {
                let n = WORDS.iter().position(|x| x == w).unwrap_or_default();
                vec![1, n as u8]
            }
            ToPad::Hit(hit) => {
                let (kind, how) = match *hit {
                    Hit::Knock(hard) => (0, hard),
                    Hit::Burst(share) => (1, share),
                    Hit::Fell => (2, 1.0),
                    Hit::Checkpoint => (3, 1.0),
                    Hit::Finish => (4, 1.0),
                    Hit::Tick(near) => (5, near),
                    Hit::Bell => (6, 1.0),
                };
                vec![2, kind, (how.clamp(0.0, 1.0) * 255.0) as u8]
            }
        }
    }

    /// None for what this build does not know: another version's.
    pub fn read(bytes: &[u8]) -> Option<ToPad> {
        match *bytes {
            [0, VERSION, stage, flags, place, wound, score, run, trick, low, high, a, b, c, d, ref offer @ ..]
                if offer.len() == 3 =>
            {
                let mode_of = |n: u8| Mode::of(n.into()).filter(|_| n != 255);
                let offer = match *offer {
                    [x, y, z] => (|| Some([mode_of(x)?, mode_of(y)?, mode_of(z)?]))(),
                    _ => None,
                };
                Some(ToPad::Face(Face {
                    stage: match stage {
                        0 => Stage::Lobby,
                        1 => Stage::Play,
                        2 => Stage::Done,
                        _ => return None,
                    },
                    mode: Mode::of(u16::from_le_bytes([low, high]).into())?,
                    free: flags & 8 != 0,
                    trick: Trick::ALL.get(usize::from(trick)).copied(),
                    run,
                    team: usize::from(flags >> 4 & 3)
                        .checked_sub(1)
                        .filter(|t| *t < 2),
                    score: (score != 255).then_some(u32::from(score)),
                    playing: flags & 1 != 0,
                    falling: flags & 2 != 0,
                    running: flags & 4 != 0,
                    place: (place != 255).then_some(usize::from(place)),
                    wound: f32::from(wound.min(12)) / 12.0,
                    clock: u32::from_le_bytes([a, b, c, d]),
                    crowd: flags & 64 != 0,
                    night: (flags & 128 != 0).then(|| offer.map_or(Tonight::Wait, Tonight::Pick)),
                }))
            }
            [1, n] => WORDS.get(usize::from(n)).map(|w| ToPad::Word(w)),
            [2, kind, how] => {
                let how = f32::from(how) / 255.0;
                Some(ToPad::Hit(match kind {
                    0 => Hit::Knock(how),
                    1 => Hit::Burst(how),
                    2 => Hit::Fell,
                    3 => Hit::Checkpoint,
                    4 => Hit::Finish,
                    5 => Hit::Tick(how),
                    6 => Hit::Bell,
                    _ => return None,
                }))
            }
            _ => None,
        }
    }

    /// Whether this is a game of another version: its phones must load another page. One that
    /// plays something this page has no such number for is, whatever it says.
    pub fn is_foreign(bytes: &[u8]) -> bool {
        match *bytes {
            [0, VERSION, _, _, _, _, _, _, _, low, high, ..] => {
                Mode::of(u16::from_le_bytes([low, high]).into()).is_none()
            }
            [0, ..] => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_arrive_as_they_were() {
        for push in [
            Vec2::ZERO,
            Vec2::X,
            -Vec2::Y,
            Vec2::new(0.6, -0.8),
            Vec2::new(-0.1, 0.02),
        ] {
            let Some(ToGame::Hand(got, true, 7)) =
                ToGame::read(&ToGame::Hand(push, true, 7).bytes())
            else {
                panic!("not a hand")
            };
            assert!(got.distance(push) < 0.006, "{got} for {push}");
        }
        let modes = Mode::ALL.map(ToGame::Mode);
        let last = ToGame::Mode(Mode::Level(39));
        for word in modes
            .into_iter()
            .chain([ToGame::Go, ToGame::Next, ToGame::Night, last])
        {
            assert_eq!(ToGame::read(&word.bytes()), Some(word));
        }
        // A phone cannot push harder than anyone else.
        let Some(ToGame::Hand(got, ..)) = ToGame::read(&[0, 127, 127, 0, 0]) else {
            panic!("not a hand")
        };
        assert!(got.length() <= 1.0001);
        for bad in [
            &[][..],
            &[0],
            &[0, 1, 2, 9, 0],
            &[7],
            &[1, 1],
            &[2, 99],
            &[2, 0, 99],
        ] {
            assert_eq!(ToGame::read(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_game_or_level_more_is_another_version() {
        let many = (0..).map_while(Mode::of).count();
        assert_eq!((VERSION, many), (9, 65), "raise VERSION with what is added");
    }

    #[test]
    fn a_face_arrives_as_it_was_and_another_versions_does_not() {
        let face = Face {
            stage: Stage::Play,
            mode: Mode::Level(39),
            free: true,
            run: 9,
            trick: Some(Trick::Drop),
            team: Some(1),
            score: Some(7),
            playing: true,
            place: Some(2),
            wound: 0.5,
            falling: true,
            running: false,
            clock: 123_456,
            crowd: true,
            night: Some(Tonight::Pick([Mode::Fuse, Mode::Paint, Mode::default()])),
        };
        let mut bytes = ToPad::Face(face).bytes();
        assert_eq!(ToPad::read(&bytes), Some(ToPad::Face(face)));
        assert!(!ToPad::is_foreign(&bytes));
        let mut newer = bytes.clone();
        newer[9..11].copy_from_slice(&9999u16.to_le_bytes());
        assert_eq!(ToPad::read(&newer), None);
        assert!(ToPad::is_foreign(&newer));
        bytes[1] = VERSION + 1;
        assert_eq!(ToPad::read(&bytes), None);
        assert!(ToPad::is_foreign(&bytes));
        for w in WORDS {
            assert_eq!(ToPad::read(&ToPad::Word(w).bytes()), Some(ToPad::Word(w)));
        }
        assert_eq!(
            ToPad::read(&ToPad::Hit(Hit::Knock(1.0)).bytes()),
            Some(ToPad::Hit(Hit::Knock(1.0)))
        );
        assert!(bytes.len() <= gfg_pad::frame::MOST_TO_PAD);
    }
}
