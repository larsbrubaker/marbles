//! Every level there is, in the order they are offered: eight to a world. Their files are built
//! in, being a few hundred bytes each (forty are smaller than one letter's mesh), and each is only
//! made into a course when it is first asked for.

use std::sync::OnceLock;

use crate::level::Level;

const FILES: [&str; 6] = [
    include_str!("../levels/timber.txt"),
    include_str!("../levels/tin.txt"),
    include_str!("../levels/flipper.txt"),
    include_str!("../levels/glass.txt"),
    include_str!("../levels/jelly.txt"),
    include_str!("../levels/magnet.txt"),
];

/// The levels whose roads were laid again after people had played them (`Mode::kept_as`).
pub const DEALT_AGAIN: std::ops::Range<usize> = 8..16;

/// Tethered's own (`tether`), kept apart from the rest.
const TIED: &str = include_str!("../levels/tether.txt");

struct Entry {
    text: &'static str,
    made: OnceLock<Level>,
}

/// A file cut where each level's name begins.
fn cut(file: &'static str) -> impl Iterator<Item = Entry> {
    let starts: Vec<usize> = (file.match_indices("name "))
        .map(|(i, _)| i)
        .filter(|i| *i == 0 || file.as_bytes()[i - 1] == b'\n')
        .chain([file.len()])
        .collect();
    (0..starts.len() - 1).map(move |i| Entry {
        text: &file[starts[i]..starts[i + 1]],
        made: OnceLock::new(),
    })
}

fn all() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| FILES.into_iter().flat_map(cut).collect())
}

fn all_tied() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| cut(TIED).collect())
}

fn made(all: &'static [Entry], n: usize) -> &'static Level {
    let entry = &all[n.min(all.len() - 1)];
    entry.made.get_or_init(|| {
        // Every one is read by a test, so none that ships is wrong.
        Level::read(entry.text).unwrap_or_else(|w| panic!("{}: {w:?}", entry.text))
    })
}

pub fn many() -> usize {
    all().len()
}

pub fn many_tied() -> usize {
    all_tied().len()
}

/// Level `n`, from 0; the last for one there is not.
pub fn get(n: usize) -> &'static Level {
    made(all(), n)
}

/// The same for Tethered's.
pub fn tied(n: usize) -> &'static Level {
    made(all_tied(), n)
}
