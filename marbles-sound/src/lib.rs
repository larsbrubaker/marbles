//! Every sound of the game, made from noise and plain waves, so there is nothing to download.
//! Here is what each is made of; who makes it is the browser's own audio (`marbles-web`) or, on a
//! desktop, `synth`. Rolling is one endless noise through a low-pass filter: faster is louder and
//! brighter. The rest are short: a knock is a thud and a click, by how hard it hit.

pub mod synth;

use marbles::music::{Note, Timbre, Voice};
use marbles::run::{Hit, Sound};
use marbles::sim::Ground;

/// How loud everything is together, and the band under it.
pub const ALL: f32 = 0.8;
pub const BAND: f32 = 0.16;
/// The shortest a faded sound's volume goes: an exponential fade cannot reach nothing.
pub const QUIET: f32 = 0.0005;
/// Seconds a note of the band takes to come up, or it clicks.
pub const RISE: f32 = 0.006;

/// What a short sound is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// A sine wave.
    Note,
    /// Noise through a band-pass filter.
    Puff,
}

/// One short sound: its pitch goes from `from` to `to` as it fades out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub made: Made,
    /// Seconds from now that it begins, and how long it is.
    pub after: f32,
    pub long: f32,
    pub from: f32,
    pub to: f32,
    /// 0 to 1.
    pub loud: f32,
}

/// What something that happened sounds like.
pub fn strikes(hit: Hit) -> Vec<Strike> {
    let made = |made, from, to, long, loud| Strike {
        made,
        after: 0.0,
        long,
        from,
        to,
        loud,
    };
    let note = |from, to, long, loud| made(Made::Note, from, to, long, loud);
    let puff = |from, to, long, loud| made(Made::Puff, from, to, long, loud);
    let later = |after, s: Strike| Strike { after, ..s };
    match hit {
        Hit::Knock(hard) => vec![
            note(210.0, 90.0, 0.12, 0.25 + 0.6 * hard),
            puff(2600.0, 900.0, 0.05, 0.15 + 0.5 * hard),
        ],
        Hit::Burst(share) => vec![
            puff(500.0, 2600.0, 0.28, 0.35 + 0.4 * share),
            note(180.0, 420.0 + 200.0 * share, 0.2, 0.25),
        ],
        Hit::Tick(near) => vec![
            puff(3200.0, 1800.0, 0.03, 0.2 + 0.3 * near),
            note(900.0 + 700.0 * near, 600.0, 0.05, 0.12 + 0.14 * near),
        ],
        Hit::Fell => vec![note(520.0, 110.0, 0.7, 0.3)],
        Hit::Checkpoint => vec![
            note(660.0, 660.0, 0.14, 0.2),
            later(0.09, note(880.0, 880.0, 0.22, 0.2)),
        ],
        // Two strokes, each a bell's own notes, which are not quite in tune.
        Hit::Bell => [(0.0, 784.0), (0.32, 622.0)]
            .into_iter()
            .flat_map(|(at, hz)| {
                [(1.0, 0.3), (2.0, 0.16), (2.4, 0.12), (4.1, 0.07)]
                    .map(|(over, loud)| later(at, note(hz * over, hz * over, 1.1 / over, loud)))
            })
            .collect(),
        Hit::Finish => [523.0, 659.0, 784.0, 1047.0]
            .into_iter()
            .enumerate()
            .map(|(i, hz)| later(0.11 * i as f32, note(hz, hz, 0.35, 0.25)))
            .collect(),
    }
}

/// How rolling sounds now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolling {
    /// The noise, where its low-pass filter shuts, and how much that rings, in decibels.
    pub loud: f32,
    pub shut: f32,
    pub ring: f32,
    /// One clear note, for glass.
    pub sing: f32,
    pub hz: f32,
}

/// Wood rumbles, tin rattles at a pitch of its own, and glass hardly does but sings.
pub fn rolling(sound: &Sound) -> Rolling {
    let fast = sound.roll;
    let (low, high, ring, hiss, sing) = match sound.on {
        Ground::Wood => (160.0, 1700.0, 0.7, 0.7, 0.0),
        Ground::Tin => (620.0, 1500.0, 9.0, 0.42, 0.0),
        Ground::Glass => (300.0, 900.0, 1.5, 0.3, 0.07),
    };
    Rolling {
        loud: fast.powf(1.3) * hiss,
        shut: low + high * fast * fast,
        ring,
        sing: fast * sing,
        hz: 700.0 + 900.0 * fast,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
}

/// One wave of a note of the band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub shape: Shape,
    pub hz: f32,
    pub long: f32,
    pub loud: f32,
}

/// What a note of a tune is made of.
pub fn waves(note: &Note, timbre: Timbre) -> impl Iterator<Item = Wave> {
    let Note { hz, long, loud, .. } = *note;
    let wave = |shape, hz, long, loud| Wave {
        shape,
        hz,
        long,
        loud,
    };
    let sine = Shape::Sine;
    let (first, second) = match note.voice {
        Voice::Lead => (
            wave(sine, hz, long, loud),
            // Struck things lose their overtone first.
            Some(wave(sine, hz * timbre.over, long * 0.4, loud * timbre.loud)),
        ),
        Voice::Pluck => (wave(Shape::Triangle, hz, long, loud * 0.6), None),
        Voice::Bass => (
            wave(sine, hz, long, loud),
            // What a phone's speaker has of it.
            Some(wave(sine, hz * 2.0, long * 0.7, loud * 0.4)),
        ),
        Voice::Block => (wave(sine, 1250.0, long, loud * 0.5), None),
    };
    std::iter::once(first).chain(second)
}

/// Endless rolling, `many` samples of it: half white, half slow wandering, which is a hard ball on
/// wood rather than a hiss. It is only heard, so any random numbers will do.
pub fn noise(many: usize) -> Vec<f32> {
    let (mut seed, mut slow) = (0x2545_F491u32, 0.0f32);
    (0..many)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            slow = slow * 0.985 + white * 0.12;
            (white * 0.3 + slow * 0.7).clamp(-1.0, 1.0)
        })
        .collect()
}
