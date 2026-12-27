//! Party night: five rounds of different games for everyone on the phones. A card says what is
//! next, the round is played, and everybody gets points for their place; then whoever is last
//! picks the next round out of three. The last round counts double, so anyone can still win.
//! `party` runs it and tells the phones, `night_look` draws it on the big screen.

use crate::course::Map;
use crate::mode::Mode;
use crate::pitch::Contest;
use crate::run::{Action, Session, Stage, Word};

pub const ROUNDS: usize = 5;
/// The fewest it is any fun for.
pub const FEWEST: usize = 2;
/// Seconds a card is up, a round's own result, and the points before a pick is made for them.
const CARD: f32 = 5.0;
pub const RESULT: f32 = 4.5;
const PATIENCE: f32 = 25.0;
/// Seconds the rest have once the first is in, and the longest a race takes with nobody in.
const HURRY: f32 = 30.0;
const LONGEST: f32 = 240.0;

/// The games it deals from, a kind to a row: an offer has one of each while there are any left.
const DECK: [&[Mode]; 3] = [
    &[
        Mode::Race(Map::Timber),
        Mode::Race(Map::Tin),
        Mode::Race(Map::Flipper),
        Mode::Race(Map::Glass),
        Mode::Race(Map::Jelly),
        Mode::Race(Map::Magnet),
    ],
    &[Mode::Knockout, Mode::Paint, Mode::Fuse],
    &[Mode::Team(Contest::Heist), Mode::Team(Contest::Football)],
];

/// Where a night has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The next round's card is up.
    Card,
    /// It is being played, or its own result shown.
    Round,
    /// The points are up, and this colour picks one of these.
    Pick(usize, [Mode; 3]),
    /// It is over.
    Over,
}

#[derive(Clone, Debug)]
pub struct Night {
    /// Every round so far, the one under way included.
    pub played: Vec<Mode>,
    /// Points by colour, for everyone who has had any part in it.
    pub points: Vec<(usize, u32)>,
    /// What the last round gave, in the same order.
    pub gained: Vec<u32>,
    pub part: Part,
    /// Seconds this part has lasted, and since the first was in of a race.
    pub age: f32,
    since_first: f32,
    seed: u64,
}

impl Night {
    /// One for these colours. `seed` is any number: what is dealt goes by it.
    pub fn new(colors: &[usize], seed: u64) -> Night {
        let mut night = Night {
            played: Vec::new(),
            points: colors.iter().map(|c| (*c, 0)).collect(),
            gained: vec![0; colors.len()],
            part: Part::Card,
            age: 0.0,
            since_first: 0.0,
            seed,
        };
        let first = night.offer(colors.len());
        let which = night.roll(3);
        night.played.push(first[which]);
        night
    }

    /// 0 up to `n`, the next of its own dice.
    fn roll(&mut self, n: usize) -> usize {
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    /// Three games not played yet that `people` can play, of different kinds if there are.
    fn offer(&mut self, people: usize) -> [Mode; 3] {
        let mut left: Vec<Vec<Mode>> = (DECK.iter())
            .map(|kind| {
                let fresh = kind.iter().filter(|m| !self.played.contains(m));
                fresh
                    .filter(|m| people > 2 || **m != Mode::Fuse)
                    .copied()
                    .collect()
            })
            .collect();
        let mut out = [Mode::default(); 3];
        for (i, slot) in out.iter_mut().enumerate() {
            // Its own kind, or the one with most left. There are ten games and five rounds.
            let most = (0..left.len()).max_by_key(|k| left[*k].len()).unwrap_or(0);
            let kind = if left[i].is_empty() { most } else { i };
            let which = self.roll(left[kind].len());
            *slot = left[kind].remove(which);
        }
        out
    }

    /// Which round it is, from 1.
    pub fn round(&self) -> usize {
        self.played.len()
    }

    pub fn is_last(&self) -> bool {
        self.round() == ROUNDS
    }

    /// Everyone and their points, the best first; level ones by colour.
    pub fn table(&self) -> Vec<(usize, u32, u32)> {
        let mut out: Vec<_> = (self.points.iter().zip(&self.gained))
            .map(|((color, points), gained)| (*color, *points, *gained))
            .collect();
        out.sort_by_key(|(color, points, _)| (u32::MAX - points, *color));
        out
    }

    /// Everyone with the most points.
    pub fn best(&self) -> Vec<usize> {
        let most = self.points.iter().map(|p| p.1).max();
        let at = self.points.iter().filter(|p| Some(p.1) == most);
        at.map(|p| p.0).collect()
    }

    /// Adds a round's points: with `n` in it, n for first and one less for everyone better.
    fn count(&mut self, places: &[(usize, Option<usize>)]) {
        for (color, _) in places {
            if !self.points.iter().any(|p| p.0 == *color) {
                self.points.push((*color, 0));
            }
        }
        self.gained = vec![0; self.points.len()];
        let rank = |p: Option<usize>| p.unwrap_or(usize::MAX);
        for (color, place) in places {
            let better = places.iter().filter(|o| rank(o.1) < rank(*place)).count();
            let worth = (places.len() - better) as u32 * if self.is_last() { 2 } else { 1 };
            if let Some(i) = self.points.iter().position(|p| p.0 == *color) {
                self.points[i].1 += worth;
                self.gained[i] = worth;
            }
        }
    }

    fn go_to(&mut self, part: Part) {
        self.part = part;
        self.age = 0.0;
        self.since_first = 0.0;
    }

    /// Whether its own picture is up in place of the game's.
    pub fn is_up(&self) -> bool {
        self.part != Part::Round
    }
}

impl Session {
    /// Begins a night for these colours; `seed` is any number.
    pub fn start_night(&mut self, colors: &[usize], seed: u64) {
        let on = self.night.as_ref().is_some_and(|n| n.part != Part::Over);
        if self.party && !on && colors.len() >= FEWEST {
            let night = Night::new(colors, seed);
            self.deal(night.played[0], colors);
            self.night = Some(night);
        }
    }

    /// Everyone here is at the start of the next round, under its card.
    fn deal(&mut self, mode: Mode, here: &[usize]) {
        self.mode = mode;
        self.seat(here);
        self.wait_in_lobby();
    }

    /// `color` picks the next round. False if it is not theirs to pick, or not on offer.
    pub fn pick_round(&mut self, color: usize, mode: Mode, here: &[usize]) -> bool {
        let Some(night) = &mut self.night else {
            return false;
        };
        let Part::Pick(who, offer) = night.part else {
            return false;
        };
        if who != color || !offer.contains(&mode) || here.is_empty() {
            return false;
        }
        night.played.push(mode);
        night.go_to(Part::Card);
        self.deal(mode, here);
        true
    }

    /// Ends a night's round that would not end by itself: a race whose last ones are idle or never
    /// get there, or a game everybody in it has left.
    fn hurry(&mut self, dt: f32, here: &[usize]) {
        let playing = self.stage == Stage::Play && !here.is_empty();
        let race = self.mode.is_race();
        let Some(night) = self
            .night
            .as_mut()
            .filter(|n| playing && n.part == Part::Round)
        else {
            return;
        };
        let mut people = self.seats.iter().filter(|s| !s.bot);
        let left = people.clone().all(|s| s.away);
        let mut late = false;
        if race && people.any(|s| s.place.is_some()) {
            let was = HURRY - night.since_first;
            night.since_first += dt;
            let now = HURRY - night.since_first;
            late = now <= 0.0;
            // The last three seconds are counted.
            if now.ceil() < was.ceil() && (0.0..=3.0).contains(&now) && !late {
                let word = Word::new(&(now.ceil() as u32).to_string(), 0.9);
                for seat in self.seats.iter_mut().filter(|s| s.place.is_none()) {
                    seat.word.clone_from(&word);
                }
            }
        }
        if left || late || (race && night.age > LONGEST) {
            self.stage = Stage::Done;
            self.stage_age = 0.0;
        }
    }

    /// Runs a night on by a frame, with these phones here: with none, it waits for them.
    pub fn night_on(&mut self, dt: f32, here: &[usize]) {
        self.hurry(dt, here);
        let done = self.stage == Stage::Done && self.stage_age > RESULT;
        let people = self.seats.iter().filter(|s| !s.bot);
        let places: Vec<_> = people.map(|s| (s.color, s.place)).collect();
        let Some(night) = self.night.as_mut().filter(|_| !here.is_empty()) else {
            return;
        };
        night.age += dt;
        match night.part {
            Part::Card if night.age > CARD => {
                night.go_to(Part::Round);
                self.seat(here);
                self.act(Action::Go);
            }
            Part::Round if done => {
                night.count(&places);
                if night.is_last() {
                    return night.go_to(Part::Over);
                }
                let offer = night.offer(here.len());
                night.go_to(Part::Pick(night.last(here), offer));
            }
            // Whoever was to pick has gone: it is the next one's.
            Part::Pick(who, offer) if !here.contains(&who) => {
                night.part = Part::Pick(night.last(here), offer);
            }
            Part::Pick(who, offer) if night.age > PATIENCE => {
                let which = night.roll(3);
                self.pick_round(who, offer[which], here);
            }
            _ => {}
        }
    }
}

impl Night {
    /// Whoever here has the fewest points; of those level, the one who got least just now.
    fn last(&self, here: &[usize]) -> usize {
        let table = self.table();
        let mut of_these = table.iter().filter(|t| here.contains(&t.0));
        let first = of_these.next().map(|t| (t.1, t.2, t.0));
        let least = of_these.fold(first, |least, t| least.map(|l| l.min((t.1, t.2, t.0))));
        least.map_or_else(|| here.first().copied().unwrap_or(0), |l| l.2)
    }
}
