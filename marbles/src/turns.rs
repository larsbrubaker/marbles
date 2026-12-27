//! What a game online tells the devices of the friends in it, and what they tell it, in the relay's
//! small messages (`gfg_pad::frame`). The host says which game begins and with whom, and then every
//! tick what each player's hands said; from that alone every device runs the same game. The first
//! byte is one that no message to or from a controller (`wire`) begins with, so the two are never
//! taken for each other.

use gfg_pad::frame::MOST_TO_PAD;

use crate::friends::Has;
use crate::mode::Mode;
use crate::night::{Night, Part};
use crate::run::{Action, Hurry, Stage};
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
const NIGHT: u8 = 72;
const STILL: u8 = 73;
const NEW_HOST: u8 = 74;
const GOES: u8 = 75;
const GIVE: u8 = 76;
const COUNT: u8 = 77;
const HEIR: u8 = 78;

/// How many ticks of this many players' hands one message takes.
pub fn turns_that_fit(players: usize) -> usize {
    (MOST_TO_PAD - 8) / (2 + 2 * players)
}
/// The most a friend's message carries.
pub const HANDS_EACH: usize = 4;

/// How a game, or its lobby, begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Begin {
    /// Which host's it is.
    pub id: u16,
    pub stage: Stage,
    pub mode: Mode,
    pub run: u8,
    pub round: u32,
    pub hurry: Hurry,
    /// Whether whoever is left behind is brought up (`pack`).
    pub pack: bool,
    pub colors: Vec<usize>,
}

/// One thing the host's game did, in the order it did them.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// A game, or its lobby, began with these players, bots left out.
    Begin(Begin),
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
    /// The friend's colour, and the host's own if it has one.
    Hello {
        color: usize,
        host: Option<usize>,
    },
    /// The host's game is of another day than this one.
    Foreign,
    /// There are eight already.
    Full,
    Begin(Begin),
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
    /// How the party night stands, if there is one.
    Night(Option<Night>),
    /// Nothing has happened, but the host is there.
    Still,
    /// The host leaves, and this friend is to go on in its place.
    Heir,
    /// This is the host now, of this number and colour: who are you, and how much have you?
    NewHost(u16, Option<usize>),
    /// The game this friend has goes on as this host's.
    Goes(u16, Option<usize>),
    /// The new host has only this many ticks: send the rest.
    Give(u32),
    /// It goes on when this has counted down to 0.
    Count(u8),
}

/// A friend to the host.
#[derive(Clone, Debug, PartialEq)]
pub enum ToHost {
    /// Here I am, with this `build`, the colour I had, if any, and this much of the game.
    Hi(u32, Option<usize>, Has),
    Hands(HandsSaid),
    /// Would you press this for everyone: `Go`, `Next`, `Night` or a `Mode`.
    Ask(Action),
    /// Ticks the new host asked for, after the first `from`.
    Ticks {
        run: u8,
        from: u32,
        turns: Vec<Turn>,
    },
}

impl ToHost {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            ToHost::Hi(build, color, has) => {
                let mut out = [&[HI][..], &build.to_le_bytes(), &[of(*color)]].concat();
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
            ToHost::Ask(Action::Night) => vec![ASK, 3],
            ToHost::Ask(_) => vec![ASK, 0],
            ToHost::Ticks { run, from, turns } => ticks(*run, *from, 0, turns),
        }
    }

    pub fn read(bytes: &[u8]) -> Option<ToHost> {
        match bytes {
            [HI, a, b, c, d, color, has @ ..] => {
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
                let build = u32::from_le_bytes([*a, *b, *c, *d]);
                Some(ToHost::Hi(build, one(*color), has))
            }
            [ASK, 0] => Some(ToHost::Ask(Action::Go)),
            [ASK, 1] => Some(ToHost::Ask(Action::Next)),
            [ASK, 3] => Some(ToHost::Ask(Action::Night)),
            [ASK, 2, low, high] => {
                let mode = Mode::of(usize::from(u16::from_le_bytes([*low, *high])))?;
                Some(ToHost::Ask(Action::Mode(mode)))
            }
            [TICKS, ..] => {
                read_ticks(bytes).map(|(run, from, _, turns)| ToHost::Ticks { run, from, turns })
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

/// A colour, or that there is none.
fn of(color: Option<usize>) -> u8 {
    color.map_or(255, |c| c as u8)
}

fn one(byte: u8) -> Option<usize> {
    (byte < 8).then_some(byte.into())
}

fn ticks(run: u8, from: u32, used: u8, turns: &[Turn]) -> Vec<u8> {
    let players = turns.first().map_or(0, |t| t.said.len());
    let mut out = vec![TICKS, used, players as u8, run];
    out.extend(from.to_le_bytes());
    for t in turns {
        let buttons = t.said.iter().enumerate();
        let buttons = buttons.map(|(i, c)| u8::from(c.button) << i);
        out.extend([t.away, buttons.fold(0, |a, b| a | b)]);
        out.extend(t.said.iter().flat_map(|c| push(*c)));
    }
    out
}

/// The run, the ticks before these, the number of the hand that comes next, and the ticks.
fn read_ticks(bytes: &[u8]) -> Option<(u8, u32, u8, Vec<Turn>)> {
    let [TICKS, used, players @ 0..=8, run, f0, f1, f2, f3, ticks @ ..] = bytes else {
        return None;
    };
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
    Some((*run, u32::from_le_bytes([*f0, *f1, *f2, *f3]), *used, turns))
}

/// A party night in one message: whose turn it is and what for, what was played, and everyone's
/// points. A night's games are all among the first of `Mode::ALL`.
fn night_bytes(night: &Night) -> Vec<u8> {
    let (part, who, offer) = match night.part {
        Part::Card => (0, 0, [0; 3]),
        Part::Round => (1, 0, [0; 3]),
        Part::Pick(who, offer) => (2, who as u8, offer.map(|m| m.number() as u8)),
        Part::Over => (3, 0, [0; 3]),
    };
    let mut out = vec![NIGHT, part, who, offer[0], offer[1], offer[2]];
    out.push((night.age * 10.0).clamp(0.0, 255.0) as u8);
    out.extend(night.seed().to_le_bytes());
    out.push(night.played.len() as u8);
    out.extend(night.played.iter().map(|m| m.number() as u8));
    for ((color, points), gained) in night.points.iter().zip(&night.gained) {
        out.extend([*color as u8, *points as u8, *gained as u8]);
    }
    out
}

fn read_night(bytes: &[u8]) -> Option<Night> {
    let [part, who, a, b, c, age, rest @ ..] = bytes else {
        return None;
    };
    let (seed, rest) = rest.split_first_chunk::<8>()?;
    let (many, rest) = rest.split_first()?;
    let (played, points) = rest.split_at_checked(usize::from(*many))?;
    let mode = |n: &u8| Mode::of(usize::from(*n));
    let part = match part {
        0 => Part::Card,
        1 => Part::Round,
        2 => Part::Pick(one(*who)?, [mode(a)?, mode(b)?, mode(c)?]),
        3 => Part::Over,
        _ => return None,
    };
    let each = points.chunks_exact(3);
    if played.is_empty() || !each.remainder().is_empty() || each.len() > 8 {
        return None;
    }
    let played = played.iter().map(mode).collect::<Option<Vec<_>>>()?;
    let colors = each.clone().map(|p| Some((one(p[0])?, u32::from(p[1]))));
    let points = colors.collect::<Option<Vec<_>>>()?;
    let gained = each.map(|p| u32::from(p[2])).collect();
    let age = f32::from(*age) / 10.0;
    Some(Night::told(
        played,
        points,
        gained,
        part,
        age,
        u64::from_le_bytes(*seed),
    ))
}

impl ToFriend {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            ToFriend::Hello { color, host } => [
                &[HELLO, *color as u8, of(*host)][..],
                &build().to_le_bytes(),
            ]
            .concat(),
            ToFriend::Foreign => vec![HELLO],
            ToFriend::Full => vec![FULL],
            ToFriend::Begin(Begin {
                id,
                stage,
                mode,
                run,
                round,
                hurry,
                pack,
                colors,
            }) => {
                let stage =
                    u8::from(*stage != Stage::Lobby) | (*hurry as u8) << 1 | u8::from(*pack) << 3;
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
            } => ticks(*run, *from, *used, turns),
            ToFriend::Check(at, hash) => {
                [&[CHECK][..], &at.to_le_bytes(), &hash.to_le_bytes()].concat()
            }
            ToFriend::Night(night) => night.as_ref().map_or(vec![NIGHT], night_bytes),
            ToFriend::Still => vec![STILL],
            ToFriend::Heir => vec![HEIR],
            ToFriend::NewHost(id, host) => {
                [&[NEW_HOST][..], &id.to_le_bytes(), &[of(*host)]].concat()
            }
            ToFriend::Goes(id, host) => [&[GOES][..], &id.to_le_bytes(), &[of(*host)]].concat(),
            ToFriend::Give(from) => [&[GIVE][..], &from.to_le_bytes()].concat(),
            ToFriend::Count(n) => vec![COUNT, *n],
        }
    }

    pub fn read(bytes: &[u8]) -> Option<ToFriend> {
        match bytes {
            [HELLO, color @ 0..8, host, theirs @ ..] if *theirs == build().to_le_bytes() => {
                Some(ToFriend::Hello {
                    color: usize::from(*color),
                    host: one(*host),
                })
            }
            [HELLO, ..] => Some(ToFriend::Foreign),
            [FULL] => Some(ToFriend::Full),
            [BEGIN, stage, run, i0, i1, m0, m1, r0, r1, r2, r3, colors @ ..] => {
                let fine = colors.len() <= 8 && colors.iter().all(|c| *c < 8);
                let mode = Mode::of(usize::from(u16::from_le_bytes([*m0, *m1])));
                Some(ToFriend::Begin(Begin {
                    id: u16::from_le_bytes([*i0, *i1]),
                    stage: if stage & 1 == 0 {
                        Stage::Lobby
                    } else {
                        Stage::Play
                    },
                    mode: mode.filter(|_| fine)?,
                    run: *run,
                    round: u32::from_le_bytes([*r0, *r1, *r2, *r3]),
                    hurry: Hurry::ALL.get(usize::from(stage >> 1 & 3)).copied()?,
                    pack: stage >> 3 & 1 == 1,
                    colors: colors.iter().map(|c| usize::from(*c)).collect(),
                }))
            }
            [TICKS, ..] => {
                let (run, from, used, turns) = read_ticks(bytes)?;
                Some(ToFriend::Ticks {
                    run,
                    from,
                    used,
                    turns,
                })
            }
            [NIGHT] => Some(ToFriend::Night(None)),
            [NIGHT, night @ ..] => read_night(night).map(|n| ToFriend::Night(Some(n))),
            [STILL] => Some(ToFriend::Still),
            [HEIR] => Some(ToFriend::Heir),
            [NEW_HOST, a, b, host] => {
                Some(ToFriend::NewHost(u16::from_le_bytes([*a, *b]), one(*host)))
            }
            [GOES, a, b, host] => Some(ToFriend::Goes(u16::from_le_bytes([*a, *b]), one(*host))),
            [GIVE, a, b, c, d] => Some(ToFriend::Give(u32::from_le_bytes([*a, *b, *c, *d]))),
            [COUNT, n @ 0..=9] => Some(ToFriend::Count(*n)),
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
        // As long as one gets: eight players, after the last round.
        let mut night = Night::new(&[0, 1, 2, 3, 4, 5, 6, 7], 1 << 60);
        night.played = Mode::ALL[..5].to_vec();
        night.points = (0..8).map(|c| (c, 48)).collect();
        let mut picking = night.clone();
        picking.part = Part::Pick(7, [Mode::Fuse, Mode::Paint, Mode::Knockout]);
        for m in [
            ToFriend::Hello {
                color: 7,
                host: Some(3),
            },
            ToFriend::Hello {
                color: 0,
                host: None,
            },
            ToFriend::Night(None),
            ToFriend::Night(Some(night)),
            ToFriend::Night(Some(picking)),
            ToFriend::Still,
            ToFriend::Heir,
            ToFriend::NewHost(0xBEEF, Some(0)),
            ToFriend::Goes(3, None),
            ToFriend::Give(70_000),
            ToFriend::Count(3),
            ToFriend::Foreign,
            ToFriend::Full,
            ToFriend::Begin(Begin {
                id: 0xBEEF,
                stage: Stage::Play,
                mode: Mode::Big(2),
                run: 200,
                round: 70_000,
                hurry: Hurry::Night,
                pack: true,
                colors: (0..8).collect(),
            }),
            ToFriend::Ticks {
                run: 9,
                from: 70_000,
                used: 200,
                turns: vec![turn.clone(); turns_that_fit(8)],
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
        let asks = [Action::Go, Action::Next, Action::Night];
        let more = [ToHost::Ask(Action::Mode(Mode::Level(39)))];
        let asks = asks.map(ToHost::Ask).into_iter();
        let ticks = Has::Ticks {
            id: 7,
            run: 2,
            ticks: 90_000,
        };
        let his =
            [Has::Nothing, Has::Lost, Has::Here, ticks].map(|h| ToHost::Hi(build(), Some(7), h));
        let more = more.into_iter().chain([
            ToHost::Hi(build(), None, Has::Nothing),
            ToHost::Ticks {
                run: 9,
                from: 70_000,
                turns: vec![turn; turns_that_fit(8)],
            },
        ]);
        for m in asks.chain(his).chain(more).chain([ToHost::Hands(hands)]) {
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
