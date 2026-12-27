//! Every game on one board of tiles, and behind the first of them every level, a world to a page:
//! the menu's, the big screen's lobby and each phone use the same boards. Pressing a game's tile
//! is `Action::Mode`; `Action::Games` opens the board and shuts it.

use agg_gui::draw_ctx::DrawCtx;
use gfg_scene::srgb;
use gfg_toy::{ease, upright, Part};
use glam::{Quat, Vec2, Vec3};

use crate::hud::{self, unit, Button, BARK, PAPER};
use crate::levels;
use crate::mode::Mode;
use crate::record::Record;
use crate::run::{time, Action};
use crate::signs::{self, Frame, Line, Signs, Stand};

/// Levels to a page.
const PAGE: usize = 8;

fn pages() -> usize {
    levels::many().div_ceil(PAGE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Games,
    /// A page of the levels, from 0.
    Levels(usize),
    /// The three a party night's last player picks from.
    Night([Mode; 3]),
}

impl Board {
    /// What is up once `action` has been pressed. `on` is the level to open at for someone who is
    /// not playing one.
    pub fn after(was: Option<Board>, action: Action, now: Mode, on: usize) -> Option<Board> {
        match (action, was) {
            (Action::Games, Some(Board::Games)) => None,
            (Action::Games, _) => Some(Board::Games),
            (Action::Levels, _) => {
                let level = match now {
                    Mode::Level(n) => n.into(),
                    _ => on,
                };
                Some(Board::Levels(level / PAGE))
            }
            (Action::Page(n), _) => Some(Board::Levels(n.min(pages() - 1))),
            _ => was,
        }
    }

    /// What its tiles do, in order.
    fn actions(self) -> Vec<Action> {
        match self {
            Board::Games => {
                let games = Mode::ALL.into_iter().map(Action::Mode);
                std::iter::once(Action::Levels).chain(games).collect()
            }
            Board::Night(offer) => offer.map(Action::Mode).to_vec(),
            Board::Levels(page) => {
                let last = levels::many().min((page + 1) * PAGE);
                let numbers = page * PAGE..last;
                (numbers.map(|n| Action::Mode(Mode::Level(n as u16)))).collect()
            }
        }
    }
}

/// How wide and tall the grid is, in tiles.
fn grid(many: usize, wide: bool) -> (usize, usize) {
    let across = match (wide, many > 6) {
        (true, true) if many > 12 => 5,
        (true, true) => 4,
        (true, false) => 3,
        (false, _) => 2,
    };
    (across, many.div_ceil(across))
}

/// A tile for each, then the way back, and the pages either side of this one.
pub fn buttons(size: Vec2, board: Board) -> Vec<Button> {
    let u = unit(size);
    let tiles = board.actions();
    let (across, down) = match board {
        Board::Night(_) if size.x < size.y => (1, 3),
        _ => grid(tiles.len(), size.x > size.y),
    };
    let gap = Vec2::new(12.0, 10.0) * u;
    let room = Vec2::new(size.x - gap.x * 2.0, size.y - 112.0 * u);
    let cell = room / Vec2::new(across as f32, down as f32) - gap;
    let tall = if size.x > size.y { 96.0 } else { 116.0 };
    let tile = Vec2::new(cell.x.min(250.0 * u), cell.y.min(tall * u));
    let all = (tile + gap) * Vec2::new(across as f32, down as f32) - gap;
    let left = (size.x - all.x) / 2.0;
    let top = 14.0 * u + room.y / 2.0 + all.y / 2.0;
    let mut out: Vec<Button> = (tiles.into_iter().enumerate())
        .map(|(i, action)| {
            let (x, y) = ((i % across) as f32, (i / across) as f32);
            Button {
                at: Vec2::new(
                    left + x * (tile.x + gap.x),
                    top - tile.y - y * (tile.y + gap.y),
                ),
                size: tile,
                action,
            }
        })
        .collect();
    if matches!(board, Board::Night(_)) {
        // It is theirs to pick: there is no way round it.
        return out;
    }
    let small = Vec2::new(78.0, 34.0) * u;
    let y = size.y - small.y - 10.0 * u;
    let mut corner = |x: f32, action| {
        out.push(Button {
            at: Vec2::new(x, y),
            size: small,
            action,
        });
    };
    corner(10.0 * u, Action::Games);
    if let Board::Levels(page) = board {
        let right = size.x - small.x - 10.0 * u;
        if page + 1 < pages() {
            corner(right, Action::Page(page + 1));
        }
        if page > 0 {
            corner(right - small.x - 8.0 * u, Action::Page(page - 1));
        }
    }
    out
}

/// The tiles and their names, `age` seconds after they came; the one being played is gold.
/// `titled`: there is room at the top to say what this is.
pub fn over(
    signs: &Signs,
    parts: &mut Vec<Part>,
    size: Vec2,
    board: Board,
    now: Mode,
    age: f32,
    titled: bool,
) {
    let f = Frame { size };
    let u = f.unit() * unit(size);
    let line = |at: Vec3, size: f32, face: u32, back: u32| Line {
        at,
        size,
        turn: upright(),
        face: srgb(face),
        back: srgb(back),
    };
    for (i, b) in buttons(size, board).iter().enumerate() {
        let middle = b.at + b.size / 2.0;
        let (name, tint) = match b.action {
            Action::Mode(mode) if mode == now => (mode.name(), signs::GOLD),
            Action::Mode(mode) => (mode.name(), mode.tint()),
            Action::Levels if matches!(now, Mode::Level(_)) => ("LEVELS", signs::GOLD),
            Action::Levels => ("LEVELS", 0xF05FA8),
            _ => {
                let text = match (b.action, board) {
                    (Action::Page(n), Board::Levels(page)) if n > page => "NEXT",
                    (Action::Page(_), _) => "PREV",
                    _ => "BACK",
                };
                signs.tile(parts, b, &f, signs::TEAL, Quat::IDENTITY, 1.0);
                let at = f.toward(f.at(middle) - Vec3::Z * 4.6 * u, 0.1);
                let l = line(at, 12.5 * u, signs::TEAL, signs::CREAM);
                signs.write(parts, text, &l, |_| Stand::STILL);
                continue;
            }
        };
        let t = (age - i as f32 * 0.035) / 0.4;
        let grow = ease::pop(t);
        if grow < 0.01 {
            continue;
        }
        let turn = Quat::from_rotation_z((1.0 - ease::spring(t)) * 0.3);
        signs.tile(parts, b, &f, tint, turn, grow);
        let big = (b.size.y * 0.34).min(b.size.x * 0.80 / signs.wide(name)) * f.unit();
        let at = f.toward(f.at(middle + Vec2::Y * b.size.y * 0.02), 0.1);
        let l = line(at, big * grow, tint, signs::PLUM);
        signs.write(parts, name, &l, |_| Stand::STILL);
    }
    let title = match board {
        // The arrows have the corner where a narrow screen would put it.
        Board::Levels(page) if size.x > size.y => {
            Mode::Level((page * PAGE) as u16).map().world_name()
        }
        Board::Games if titled => "PICK A GAME",
        Board::Night(_) => "YOU PICK",
        _ => return,
    };
    let high = (26.0 * u).min(f.wide() * 0.4 / signs.wide(title));
    let at = f.at(Vec2::new(size.x / 2.0, size.y - 40.0 * unit(size)));
    let l = line(at, high, signs::GOLD, signs::PLUM);
    signs.write(parts, title, &l, |i| signs::arrive(i, age, 1e9));
}

/// What each is, in a line on its tile: for a level, how it has gone in `record`.
pub fn print(ctx: &mut dyn DrawCtx, size: Vec2, board: Board, record: Option<&Record>) {
    for b in buttons(size, board) {
        let how = match b.action {
            Action::Levels => format!("{} long roads, easy all the way", levels::many()),
            Action::Mode(mode @ Mode::Level(n)) => match record.and_then(|r| r.best(mode)) {
                Some(best) => format!("Level {}, best {}", n + 1, time(best)),
                None => format!("Level {}", n + 1),
            },
            Action::Mode(mode) => mode.rule().to_string(),
            _ => continue,
        };
        let fit = hud::fit(ctx, &how, b.size.y * 0.16, b.size.x * 0.80);
        let (x, y) = (b.at.x + b.size.x / 2.0, b.at.y + b.size.y * 0.22);
        hud::text(ctx, &how, x, y, fit, BARK);
    }
    let u = unit(size);
    let how = match board {
        Board::Night(_) => "You are last, so the next round is yours to choose".to_string(),
        Board::Games => "Alone or with friends: every one of them".to_string(),
        Board::Levels(page) => format!("World {} of {}. Play any of them", page + 1, pages()),
    };
    hud::banner(ctx, &how, size.x / 2.0, 8.0 * u, 11.0 * u, PAPER);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_has_a_tile_and_no_tiles_overlap() {
        for size in [Vec2::new(390.0, 780.0), Vec2::new(780.0, 390.0)] {
            let mut found = 0;
            let boards = std::iter::once(Board::Games).chain((0..pages()).map(Board::Levels));
            for board in boards {
                let all = buttons(size, board);
                let level = |b: &&Button| matches!(b.action, Action::Mode(Mode::Level(_)));
                found += all.iter().filter(level).count();
                for (i, a) in all.iter().enumerate() {
                    assert!(a.at.min_element() >= 0.0 && (a.at + a.size).cmple(size).all());
                    for b in &all[..i] {
                        let apart = (a.at + a.size).cmple(b.at) | (b.at + b.size).cmple(a.at);
                        assert!(apart.any(), "{size}, {board:?}: {a:?} on {b:?}");
                    }
                }
            }
            assert_eq!(found, levels::many());
        }
    }

    #[test]
    fn the_levels_open_where_the_player_has_got_to() {
        let open = |now, on| Board::after(Some(Board::Games), Action::Levels, now, on);
        assert_eq!(open(Mode::Level(17), 0), Some(Board::Levels(2)));
        assert_eq!(open(Mode::Knockout, 9), Some(Board::Levels(1)));
        let page = Some(Board::Levels(1));
        assert_eq!(
            Board::after(page, Action::Games, Mode::Knockout, 0),
            Some(Board::Games)
        );
    }
}
