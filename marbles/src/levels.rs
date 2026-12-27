//! Every level there is, in the order they are offered: eight to a world. Their files are built
//! in, being a few hundred bytes each (forty are smaller than one letter's mesh), and each is only
//! made into a course when it is first asked for.

use std::sync::OnceLock;

use crate::level::Level;

const FILES: [&str; 5] = [
    include_str!("../levels/timber.txt"),
    include_str!("../levels/tin.txt"),
    include_str!("../levels/flipper.txt"),
    include_str!("../levels/glass.txt"),
    include_str!("../levels/jelly.txt"),
];

struct Entry {
    text: &'static str,
    made: OnceLock<Level>,
}

/// Each file cut where a level's name begins.
fn all() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let cut = |file: &'static str| {
            let starts: Vec<usize> = (file.match_indices("name "))
                .map(|(i, _)| i)
                .filter(|i| *i == 0 || file.as_bytes()[i - 1] == b'\n')
                .chain([file.len()])
                .collect();
            let of = move |w: &[usize]| &file[w[0]..w[1]];
            starts.windows(2).map(of).collect::<Vec<_>>()
        };
        (FILES.into_iter().flat_map(cut))
            .map(|text| Entry {
                text,
                made: OnceLock::new(),
            })
            .collect()
    })
}

pub fn many() -> usize {
    all().len()
}

/// Level `n`, from 0; the last for one there is not.
pub fn get(n: usize) -> &'static Level {
    let entry = &all()[n.min(many() - 1)];
    entry.made.get_or_init(|| {
        // Every one is read by a test, so none that ships is wrong.
        Level::read(entry.text).unwrap_or_else(|w| panic!("{}: {w:?}", entry.text))
    })
}
