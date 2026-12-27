//! A tune for each world, written as text: eight bars and eight more, over a chord to the bar, and
//! then round again. A few hundred bytes each, so there is nothing to download. `notes` makes
//! them into what to play and when; the page does the playing (`marbles-web`).
//!
//! A bar of melody is eight characters, one an eighth: a degree of the scale, 8 and 9 being the
//! first two an octave up, `.` for nothing new. The middle and the start of a bar are notes of its
//! chord (a test sees to it), which is most of why it sounds right.

use crate::course::Map;

/// Eighths in a bar.
const BAR: usize = 8;

/// What plays a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The world's own, for the melody.
    Lead,
    /// Short and soft, for the chords.
    Pluck,
    Bass,
    /// A tap with no pitch to speak of.
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// Seconds from the start of the tune, and how long it rings.
    pub at: f32,
    pub long: f32,
    pub hz: f32,
    /// 0 to 1.
    pub loud: f32,
    pub voice: Voice,
}

/// How a world's melody is struck: how long a note rings, and how loud its overtone is and
/// how far above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timbre {
    pub ring: f32,
    pub over: f32,
    pub loud: f32,
}

struct Tune {
    /// Beats a minute.
    pace: f32,
    /// The note 1 is, as a piano's keys are numbered (60 is middle C), and the scale's steps.
    key: i32,
    scale: [i32; 7],
    /// How much later than even the second of two eighths comes, as a share of one.
    swing: f32,
    chords: &'static str,
    bars: &'static str,
    timbre: Timbre,
}

const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
const DORIAN: [i32; 7] = [0, 2, 3, 5, 7, 9, 10];

fn tune(of: Map) -> Tune {
    let timbre = |ring, over, loud| Timbre { ring, over, loud };
    match of {
        // A marimba, strolling.
        Map::Timber => Tune {
            pace: 112.0,
            key: 67,
            scale: MAJOR,
            swing: 0.24,
            chords: "1645 1625 4151 4125",
            bars: "5.35 8.5. 6.86 3.3. 4.64 8.6. 5.43 2... 5.35 8.5. 6.86 3.6. 4.32 6.4. 7.65 5...
                   6.68 6.4. 5.35 5.3. 2.24 5.4. 3.21 1... 6.68 8.6. 5.35 8.5. 4.32 2.4. 5.67 5...",
            timbre: timbre(0.42, 3.9, 0.22),
        },
        // Clockwork.
        Map::Tin => Tune {
            pace: 126.0,
            key: 62,
            scale: DORIAN,
            swing: 0.0,
            chords: "1141 1151 4411 7755",
            bars: "1.1. 3.1. 5.5. 3... 4.4. 6.4. 5.3. 1... 1.1. 3.1. 5.5. 8... 7.5. 2.5. 1... 1...
                   4.46 8.6. 6.64 4... 5.53 1.3. 3.35 5... 7.72 4.2. 2.27 7... 5.57 2.7. 5... 5...",
            timbre: timbre(0.22, 5.4, 0.35),
        },
        Map::Flipper => Tune {
            pace: 138.0,
            key: 65,
            scale: MAJOR,
            swing: 0.12,
            chords: "1415 1451 6415 6455",
            bars: "1358 5.3. 4.68 6.4. 5.35 1.3. 2..5 7... 1358 5.3. 4.68 8.6. 7.65 2.5. 1... 1...
                   6.86 8.6. 4.64 6.4. 3.53 5.3. 2.42 5... 6.86 8.8. 8.64 6.8. 7.57 9.7. 5... 7...",
            timbre: timbre(0.3, 2.0, 0.4),
        },
        // Bells, in no hurry.
        Map::Glass => Tune {
            pace: 84.0,
            key: 72,
            scale: MAJOR,
            swing: 0.0,
            chords: "1341 6345 4536 4511",
            bars: "5... 3.5. 7... 5... 6... 8.6. 5... 3... 8... 6.3. 7... 5.3. 6... 4.1. 2... 5...
                   4.6. 8... 5.7. 9... 7.5. 3... 6.3. 1... 4.6. 8.6. 7.5. 2.5. 3... 1... 1... ....",
            timbre: timbre(1.3, 2.76, 0.3),
        },
        Map::Jelly => Tune {
            pace: 104.0,
            key: 60,
            scale: MAJOR,
            swing: 0.33,
            chords: "1144 5415 4411 2255",
            bars: "1.35 5.3. 8.53 5... 4.68 6.4. 8.64 6... 5.72 2.7. 4.64 4.6. 5.35 3.1. 2... 5...
                   6.86 6.4. 4.64 8... 5.85 5.3. 3.53 1... 2.42 6.4. 4.64 2... 5.72 5.7. 2... 5...",
            timbre: timbre(0.36, 1.5, 0.3),
        },
        // Far out.
        Map::Magnet => Tune {
            pace: 96.0,
            key: 64,
            scale: MINOR,
            swing: 0.0,
            chords: "1637 1645 6711 6755",
            bars: "1.5. 8.5. 6.3. 8... 3.5. 7.5. 7.4. 2... 1.5. 8.5. 6.8. 3... 4.6. 8.6. 5... 7...
                   8.6. 3.6. 9.7. 4.7. 8.5. 3.5. 1... 5... 6.8. 3.8. 7.9. 4.9. 5.7. 2.7. 5... 2...",
            timbre: timbre(0.8, 1.005, 0.9),
        },
    }
}

/// How this world's melody sounds.
pub fn timbre(of: Map) -> Timbre {
    tune(of).timbre
}

fn degrees(text: &str) -> Vec<Option<i32>> {
    let marks = text.bytes().filter(|b| !b.is_ascii_whitespace());
    marks
        .map(|b| b.is_ascii_digit().then(|| i32::from(b - b'1')))
        .collect()
}

impl Tune {
    /// The pitch of a degree of the scale, counted from 0.
    fn hz(&self, degree: i32) -> f32 {
        let key = self.key + self.scale[degree.rem_euclid(7) as usize] + 12 * degree.div_euclid(7);
        440.0 * 2f32.powf((key - 69) as f32 / 12.0)
    }
}

/// Everything in one time round the tune, first to last, and how many seconds that is.
pub fn notes(of: Map) -> (Vec<Note>, f32) {
    let t = tune(of);
    let eighth = 30.0 / t.pace;
    let time = |n: usize| (n as f32 + t.swing * (n % 2) as f32) * eighth;
    let mut out = Vec::new();
    for (bar, chord) in degrees(t.chords).into_iter().flatten().enumerate() {
        let start = bar * BAR;
        let mut add = |n: usize, degree: i32, long: f32, loud: f32, voice| {
            out.push(Note {
                at: time(start + n),
                long,
                hz: t.hz(degree),
                loud,
                voice,
            });
        };
        add(0, chord - 14, eighth * 3.0, 0.8, Voice::Bass);
        add(4, chord - 14 + 4, eighth * 2.0, 0.55, Voice::Bass);
        for n in [2, 6] {
            for tone in [0, 2, 4] {
                add(n, (chord + tone) % 7 - 7, eighth * 1.2, 0.35, Voice::Pluck);
            }
        }
        for (n, loud) in [(2, 0.5), (3, 0.2), (6, 0.5), (7, 0.25)] {
            add(n, 7, 0.05, loud, Voice::Block);
        }
    }
    for (n, degree) in degrees(t.bars).into_iter().enumerate() {
        if let Some(degree) = degree {
            out.push(Note {
                at: time(n),
                long: t.timbre.ring,
                hz: t.hz(degree),
                loud: if n % 4 == 0 { 0.8 } else { 0.6 },
                voice: Voice::Lead,
            });
        }
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    (out, degrees(t.bars).len() as f32 * eighth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tune_is_whole_bars_that_sit_on_their_chords() {
        for map in Map::ALL {
            let t = tune(map);
            let chords: Vec<i32> = degrees(t.chords).into_iter().flatten().collect();
            let bars = degrees(t.bars);
            assert_eq!(bars.len(), chords.len() * BAR, "{map:?}");
            for (n, chord) in chords.iter().enumerate() {
                for beat in [0, 4] {
                    let Some(d) = bars[n * BAR + beat] else {
                        continue;
                    };
                    let over = (d - chord).rem_euclid(7);
                    assert!([0, 2, 4].contains(&over), "{map:?}, bar {}", n + 1);
                }
            }
        }
    }

    #[test]
    fn a_tune_goes_round_without_a_gap_and_stays_where_small_speakers_reach() {
        for map in Map::ALL {
            let (notes, long) = notes(map);
            assert!((20.0..60.0).contains(&long), "{map:?}: {long} s");
            assert_eq!(notes[0].at, 0.0);
            assert!(notes.windows(2).all(|w| w[0].at <= w[1].at));
            for n in &notes {
                assert!(n.at < long && n.long > 0.0 && n.loud <= 1.0);
                assert!((60.0..2200.0).contains(&n.hz), "{map:?}: {} Hz", n.hz);
            }
        }
    }
}
