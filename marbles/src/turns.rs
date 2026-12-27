//! What a game online tells the devices of the friends in it, and what they tell it, in the relay's
//! small messages (`gfg_pad::frame`). The host says which game begins and with whom, and then every
//! tick what each player's hands said; from that alone every device runs the same game. The first
//! byte is one that no message to or from a controller (`wire`) begins with, so the two are never
//! taken for each other.

use gfg_pad::frame::MOST_TO_PAD;

use crate::friends::Has;
use crate::mode::Mode;
use crate::run::{Action, Stage};
use crate::sim::Command;

/// Which game this is, to the last line (`build.rs`): friends must all have the same.
pub fn build() -> u32 {
    env!("MARBLES_BUILD").parse().unwrap_or(0)
}

const HELLO: u8 = 64;
const BEGIN: u8 = 65;
const TICKS: u8 = 66;
const CHECK: u8 = 67;
const FULL: u8 = 68;
const HANDS: u8 = 69;
const HI: u8 = 70;
const ASK: u8 = 71;

/// How many ticks of this many players' hands one message takes.
pub fn turns_that_fit(players: usize) -> usize {
    (MOST_TO_PAD - 8) / (2 + 2 * players)
}
/// The most a friend's message carries.
pub const HANDS_EACH: usize = 4;

/// One thing the host's game did, in the order it did them.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// A game, or its lobby, began with these players, bots left out.
    Begin {
        stage: Stage,
        mode: Mode,
        run: u8,
        round: u32,
        colors: Vec<usize>,
    },
    /// A tick, by seat. `used` counts what each friend has sent that is in the game by now.
    Tick {
        said: Vec<Command>,
        away: Vec<bool>,
        used: Vec<u8>,
    },
    /// What `Sim::hash` is now.
    Check(u32),
}

/// One tick as a friend hears it.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub said: Vec<Command>,
    /// A bit for each seat whose player is gone.
    pub away: u8,
}

/// The host to one friend.
#[derive(Clone, Debug, PartialEq)]
pub enum ToFriend {
    /// The friend's colour.
    Hello(usize),
    /// The host's game is of another day than this one.
    Foreign,
    /// There are eight already.
    Full,
    Begin {
        /// Which host's.
        id: u16,
        stage: Stage,
        mode: Mode,
        run: u8,
        round: u32,
        colors: Vec<usize>,
    },
    /// Ticks of a run, after the first `from` of them. `used` is the number of the friend's own
    /// hand that comes next.
    Ticks {
        run: u8,
        from: u32,
        used: u8,
        turns: Vec<Turn>,
    },
    /// What `Sim::hash` was after this many ticks.
    Check(u32, u32),
}

/// A friend to the host.
#[derive(Clone, Debug, PartialEq)]
pub enum ToHost {
    /// Here I am, with this `build` and this much of the game.
    Hi(u32, Has),
    Hands(HandsSaid),
    /// Would you press this for everyone: `Go`, `Next` or a `Mode`.
    Ask(Action),
}

impl ToHost {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            ToHost::Hi(build, has) => {
                let mut out = [&[HI][..], &build.to_le_bytes()].concat();
                match has {
                    Has::Nothing => {}
                    Has::Lost => out.push(0),
                    Has::Here => out.push(1),
                    Has::Ticks { id, run, ticks } => {
                        out.extend(id.to_le_bytes());
                        out.push(*run);
                        out.extend(ticks.to_le_bytes());
                    }
                }
                out
            }
            ToHost::Hands(hands) => hands.bytes(),
            ToHost::Ask(Action::Mode(mode)) => {
                [&[ASK, 2][..], &(mode.number() as u16).to_le_bytes()].concat()
            }
            ToHost::Ask(Action::Next) => vec![ASK, 1],
            ToHost::Ask(_) => vec![ASK, 0],
        }
    }

    pub fn read(bytes: &[u8]) -> Option<ToHost> {
        match bytes {
            [HI, a, b, c, d, has @ ..] => {
                let has = match *has {
                    [] => Has::Nothing,
                    [0] => Has::Lost,
                    [1] => Has::Here,
                    [i0, i1, run, a, b, c, d] => Has::Ticks {
                        id: u16::from_le_bytes([i0, i1]),
                        run,
                        ticks: u32::from_le_bytes([a, b, c, d]),
                    },
                    _ => return None,
                };
                Some(ToHost::Hi(u32::from_le_bytes([*a, *b, *c, *d]), has))
            }
            [ASK, 0] => Some(ToHost::Ask(Action::Go)),
            [ASK, 1] => Some(ToHost::Ask(Action::Next)),
            [ASK, 2, low, high] => {
                let mode = Mode::of(usize::from(u16::from_le_bytes([*low, *high])))?;
                Some(ToHost::Ask(Action::Mode(mode)))
            }
            _ => HandsSaid::read(bytes).map(ToHost::Hands),
        }
    }
}

/// What its hands said in the ticks from the `from`th of a run on.
#[derive(Clone, Debug, PartialEq)]
pub struct HandsSaid {
    pub run: u8,
    pub from: u8,
    pub said: Vec<Command>,
}

fn push(c: Command) -> [u8; 2] {
    c.push.map(|v| v as u8)
}

fn command([x, y]: [u8; 2], button: bool) -> Command {
    // -128 is not something a hand says.
    let axis = |v: u8| (v as i8).max(-127);
    Command {
        push: [axis(x), axis(y)],
        button,
    }
}

impl ToFriend {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            ToFriend::Hello(color) => [&[HELLO, *color as u8][..], &build().to_le_bytes()].concat(),
            ToFriend::Foreign => vec![HELLO],
            ToFriend::Full => vec![FULL],
            ToFriend::Begin {
                id,
                stage,
                mode,
                run,
                round,
                colors,
            } => {
                let stage = u8::from(*stage != Stage::Lobby);
                let mut out = vec![BEGIN, stage, *run];
                out.extend(id.to_le_bytes());
                out.extend((mode.number() as u16).to_le_bytes());
                out.extend(round.to_le_bytes());
                out.extend(colors.iter().map(|c| *c as u8));
                out
            }
            ToFriend::Ticks {
                run,
                from,
                used,
                turns,
            } => {
                let players = turns.first().map_or(0, |t| t.said.len());
                let mut out = vec![TICKS, *used, players as u8, *run];
                out.extend(from.to_le_bytes());
                for t in turns {
                    let buttons = t.said.iter().enumerate();
                    let buttons = buttons.map(|(i, c)| u8::from(c.button) << i);
                    out.extend([t.away, buttons.fold(0, |a, b| a | b)]);
                    out.extend(t.said.iter().flat_map(|c| push(*c)));
                }
                out
            }
            ToFriend::Check(at, hash) => {
                [&[CHECK][..], &at.to_le_bytes(), &hash.to_le_bytes()].concat()
            }
        }
    }

    pub fn read(bytes: &[u8]) -> Option<ToFriend> {
        match bytes {
            [HELLO, color @ 0..8, theirs @ ..] if *theirs == build().to_le_bytes() => {
                Some(ToFriend::Hello(usize::from(*color)))
            }
            [HELLO, ..] => Some(ToFriend::Foreign),
            [FULL] => Some(ToFriend::Full),
            [BEGIN, stage, run, i0, i1, m0, m1, r0, r1, r2, r3, colors @ ..] => {
                let fine = colors.len() <= 8 && colors.iter().all(|c| *c < 8);
                let mode = Mode::of(usize::from(u16::from_le_bytes([*m0, *m1])));
                Some(ToFriend::Begin {
                    id: u16::from_le_bytes([*i0, *i1]),
                    stage: if *stage == 0 {
                        Stage::Lobby
                    } else {
                        Stage::Play
                    },
                    mode: mode.filter(|_| fine)?,
                    run: *run,
                    round: u32::from_le_bytes([*r0, *r1, *r2, *r3]),
                    colors: colors.iter().map(|c| usize::from(*c)).collect(),
                })
            }
            [TICKS, used, players @ 0..=8, run, f0, f1, f2, f3, ticks @ ..] => {
                let long = 2 + 2 * usize::from(*players);
                if ticks.len() % long != 0 {
                    return None;
                }
                let turn = |t: &[u8]| Turn {
                    away: t[0],
                    said: (t[2..].chunks_exact(2).enumerate())
                        .map(|(i, p)| command([p[0], p[1]], t[1] >> i & 1 == 1))
                        .collect(),
                };
                let turns = ticks.chunks_exact(long).map(turn).collect();
                Some(ToFriend::Ticks {
                    run: *run,
                    from: u32::from_le_bytes([*f0, *f1, *f2, *f3]),
                    used: *used,
                    turns,
                })
            }
            [CHECK, a, b, c, d, hash @ ..] => {
                let hash = u32::from_le_bytes(hash.try_into().ok()?);
                Some(ToFriend::Check(u32::from_le_bytes([*a, *b, *c, *d]), hash))
            }
            _ => None,
        }
    }
}

impl HandsSaid {
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = vec![HANDS, self.run, self.from];
        for c in &self.said {
            out.extend(push(*c));
            out.push(u8::from(c.button));
        }
        out
    }

    pub fn read(bytes: &[u8]) -> Option<HandsSaid> {
        let [HANDS, run, from, said @ ..] = bytes else {
            return None;
        };
        let said = said.chunks_exact(3);
        (said.remainder().is_empty()).then(|| HandsSaid {
            run: *run,
            from: *from,
            said: said.map(|c| command([c[0], c[1]], c[2] == 1)).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gfg_pad::frame::MOST_TO_HOST;

    fn said(n: usize) -> Vec<Command> {
        let one = |i: usize| Command {
            push: [i as i8 * 15 - 127, 127 - i as i8],
            button: i % 3 == 1,
        };
        (0..n).map(one).collect()
    }

    #[test]
    fn everything_reads_back_and_fits_the_relay() {
        let turn = Turn {
            said: said(8),
            away: 0b1010_0001,
        };
        for m in [
            ToFriend::Hello(7),
            ToFriend::Foreign,
            ToFriend::Full,
            ToFriend::Begin {
                id: 0xBEEF,
                stage: Stage::Play,
                mode: Mode::Big(2),
                run: 200,
                round: 70_000,
                colors: (0..8).collect(),
            },
            ToFriend::Ticks {
                run: 9,
                from: 70_000,
                used: 200,
                turns: vec![turn; turns_that_fit(8)],
            },
            ToFriend::Check(120, 0xDEAD_BEEF),
        ] {
            let bytes = m.bytes();
            assert!(bytes.len() <= MOST_TO_PAD, "{m:?} is {}", bytes.len());
            assert_eq!(ToFriend::read(&bytes), Some(m));
        }
        let hands = HandsSaid {
            run: 3,
            from: 255,
            said: said(HANDS_EACH),
        };
        let asks = [Action::Go, Action::Next, Action::Mode(Mode::Level(39))];
        let asks = asks.map(ToHost::Ask).into_iter();
        let ticks = Has::Ticks {
            id: 7,
            run: 2,
            ticks: 90_000,
        };
        let his = [Has::Nothing, Has::Lost, Has::Here, ticks].map(|h| ToHost::Hi(build(), h));
        for m in asks.chain(his).chain([ToHost::Hands(hands)]) {
            assert!(m.bytes().len() <= MOST_TO_HOST);
            assert_eq!(ToHost::read(&m.bytes()), Some(m));
        }
    }

    #[test]
    fn nonsense_is_nothing_and_a_controller_is_not_a_friend() {
        for bytes in [
            &[][..],
            &[BEGIN],
            &[BEGIN, 1, 0, 0, 0, 255, 255, 0, 0, 0, 0],
            &[TICKS, 0, 9, 0, 0, 0, 0, 0],
        ] {
            assert_eq!(ToFriend::read(bytes), None, "{bytes:?}");
        }
        assert_eq!(ToFriend::read(&[TICKS, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1]), None);
        assert_eq!(HandsSaid::read(&[HANDS, 0, 0, 1]), None);
        for first in 0..HELLO {
            assert_eq!(HandsSaid::read(&[first, 0, 0]), None);
        }
        use crate::wire::ToGame;
        assert_eq!(ToGame::read(&[HANDS, 0, 0, 1, 2, 0]), None);
    }
}
