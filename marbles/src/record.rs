//! How each game has gone on this device: by course or level and way of steering, how often it was
//! run, finished, and the best time. It is kept from one visit to the next as a few lines of text,
//! which whoever runs the game stores (`marbles-web`: in the browser).

use std::collections::BTreeMap;

use crate::levels;
use crate::mode::Mode;

/// How one way of steering has done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Runs begun with a push; a run left at the start line does not count.
    pub runs: u32,
    pub finishes: u32,
    /// Ticks.
    pub best: Option<u32>,
}

/// One for each way of steering here, and the last for a phone's, whichever way it steers.
type Tallies = [Tally; 4];

/// By the game's name, so that one added or moved leaves the rest as they were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record(BTreeMap<String, Tallies>);

impl Record {
    pub fn tally(&self, mode: Mode, way: usize) -> Tally {
        self.0
            .get(&mode.kept_as())
            .map_or(Tally::default(), |t| t[way])
    }

    pub(crate) fn tally_mut(&mut self, mode: Mode, way: usize) -> &mut Tally {
        &mut self.0.entry(mode.kept_as()).or_default()[way]
    }

    /// The best time, whatever steered it.
    pub fn best(&self, mode: Mode) -> Option<u32> {
        let tallies = self.0.get(&mode.kept_as())?;
        tallies.iter().filter_map(|t| t.best).min()
    }

    /// The first level not yet finished; the first of all once every one is.
    pub fn next_level(&self) -> usize {
        let open = |n: &usize| self.best(Mode::Level(*n as u16)).is_none();
        (0..levels::many()).find(open).unwrap_or(0)
    }

    /// What to keep when another tab may have written since: `kept` is what is there now, and
    /// this has gone on from `was`. Its new runs are added and the better time of each stays.
    pub fn onto(&self, kept: &Record, was: &Record) -> Record {
        let mut out = kept.clone();
        for (name, tallies) in &self.0 {
            let before = was.0.get(name).copied().unwrap_or_default();
            let there = out.0.entry(name.clone()).or_default();
            for (way, now) in tallies.iter().enumerate() {
                let t = &mut there[way];
                t.runs += now.runs.saturating_sub(before[way].runs);
                t.finishes += now.finishes.saturating_sub(before[way].finishes);
                t.best = t.best.into_iter().chain(now.best).min();
            }
        }
        out
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for (name, tallies) in &self.0 {
            for (way, t) in tallies.iter().enumerate().filter(|(_, t)| t.runs > 0) {
                let best = t.best.unwrap_or(0);
                out += &format!("{way} {} {} {best} {name}\n", t.runs, t.finishes);
            }
        }
        out
    }

    /// What `text` wrote. A line that makes no sense is left out.
    pub fn read(text: &str) -> Record {
        let mut out = Record::default();
        for line in text.lines() {
            let mut words = line.splitn(5, ' ');
            let mut number = || words.next()?.parse::<u32>().ok();
            let (Some(way), Some(runs), Some(finishes), Some(best)) =
                (number(), number(), number(), number())
            else {
                continue;
            };
            if let (Some(name), 0..=3) = (words.next(), way) {
                out.0.entry(name.to_string()).or_default()[way as usize] = Tally {
                    runs,
                    finishes,
                    best: (best > 0).then_some(best),
                };
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tabs_keep_what_each_of_them_did() {
        let play = |r: &mut Record, level: u16, best: u32| {
            let t = r.tally_mut(Mode::Level(level), 0);
            (t.runs, t.finishes) = (t.runs + 1, t.finishes + 1);
            t.best = t.best.into_iter().chain([best]).min();
        };
        let mut was = Record::default();
        play(&mut was, 0, 500);
        let (mut one, mut two) = (was.clone(), was.clone());
        play(&mut one, 1, 700);
        play(&mut one, 0, 450);
        play(&mut two, 0, 480);
        play(&mut two, 2, 900);
        let kept = one.onto(&was, &was);
        let kept = two.onto(&kept, &was);
        assert_eq!(kept.tally(Mode::Level(0), 0).runs, 3);
        assert_eq!(kept.best(Mode::Level(0)), Some(450));
        assert_eq!(kept.next_level(), 3);
        // Nothing new counts for nothing.
        assert_eq!(kept.onto(&kept, &kept), kept);
    }

    #[test]
    fn a_record_reads_back_as_it_was() {
        let mut r = Record::default();
        assert_eq!(r.next_level(), 0);
        let t = r.tally_mut(Mode::Level(0), 2);
        (t.runs, t.finishes, t.best) = (3, 1, Some(4321));
        r.tally_mut(Mode::default(), 3).runs = 2;
        let back = Record::read(&r.text());
        assert_eq!(back, r);
        assert_eq!(back.next_level(), 1);
        assert_eq!(back.best(Mode::Level(0)), Some(4321));
        assert_eq!(back.best(Mode::default()), None);
        // Whatever else is found there does no harm.
        for bad in ["", "junk", "9 1 1 1 TIN WORKS", "1 2", "a b c d e"] {
            assert_eq!(Record::read(bad), Record::default(), "{bad:?}");
        }
    }
}
