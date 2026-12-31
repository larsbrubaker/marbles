//! Makes the sounds where there is no browser to: the sums of its oscillators, filters and fades
//! (the Web Audio specification's), so a game sounds the same on a desktop. The game's thread has
//! the `Player` and the audio's the `Synth`, which never waits, and asks for no memory once made.

use std::f32::consts::TAU;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

use marbles::course::Map;
use marbles::music::{notes, timbre, Note, Timbre};
use marbles::run::Sound;

use crate::{
    noise, rolling, strikes, waves, Made, Rolling, Shape, Strike, Wave, ALL, BAND, QUIET, RISE,
};

/// The most sounds at once, and words on their way to the synth: more are not heard.
const VOICES: usize = 160;
const WORDS: usize = 512;
/// Seconds without a word from the game until it is taken to be asleep: rolling and tune rest.
const ASLEEP: f32 = 0.4;
/// Samples from one look at a filter's pitch to the next.
const STEP: u32 = 16;

enum Word {
    Frame(Rolling, Option<Map>),
    Strike(Strike),
}

/// The game's end.
pub struct Player(SyncSender<Word>);

impl Player {
    /// This frame's sounds, over the tune of `tune`.
    pub fn play(&self, sound: &Sound, tune: Option<Map>) {
        // A sound there is no room for is a sound not heard; the game goes on.
        let _ = self.0.try_send(Word::Frame(rolling(sound), tune));
        for strike in sound.hits.iter().flat_map(|h| strikes(*h)) {
            let _ = self.0.try_send(Word::Strike(strike));
        }
    }
}

/// Both ends, for a device that takes `rate` samples a second.
pub fn pair(rate: f32) -> (Player, Synth) {
    let (send, words) = sync_channel(WORDS);
    (Player(send), Synth::new(rate, words))
}

/// A second-order filter, by its last two samples in and out.
#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Filter {
    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        self.b = b.map(|v| v / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    /// `ring` is in decibels.
    fn low_pass(&mut self, hz: f32, ring: f32, rate: f32) {
        let (sin, cos) = turn(hz, rate);
        let wide = sin / (2.0 * 10f32.powf(ring / 20.0));
        let b = (1.0 - cos) / 2.0;
        self.set([b, 2.0 * b, b], [1.0 + wide, -2.0 * cos, 1.0 - wide]);
    }

    fn band_pass(&mut self, hz: f32, rate: f32) {
        let (sin, cos) = turn(hz, rate);
        let wide = sin / 2.0;
        self.set([wide, 0.0, -wide], [1.0 + wide, -2.0 * cos, 1.0 - wide]);
    }

    fn run(&mut self, x: f32) -> f32 {
        let ([b0, b1, b2], [a1, a2]) = (self.b, self.a);
        let y = b0 * x + b1 * self.x[0] + b2 * self.x[1] - a1 * self.y[0] - a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

fn turn(hz: f32, rate: f32) -> (f32, f32) {
    (TAU * hz.min(rate * 0.45) / rate).sin_cos()
}

/// Goes after what it should be, most of the way in `slow` seconds.
#[derive(Clone, Copy)]
struct Eased {
    now: f32,
    to: f32,
    share: f32,
}

impl Eased {
    fn new(now: f32, slow: f32, rate: f32) -> Eased {
        let share = 1.0 - (-1.0 / (slow * rate)).exp();
        Eased {
            now,
            to: now,
            share,
        }
    }

    fn next(&mut self) -> f32 {
        self.now += (self.to - self.now) * self.share;
        // A number too small to hear is also slow to work with.
        if self.to == 0.0 && self.now < 1e-6 {
            self.now = 0.0;
        }
        self.now
    }
}

#[derive(Clone, Copy)]
enum Source {
    Wave(Shape),
    Noise(Filter),
}

/// A short sound under way. Pitch and loudness go by a share of themselves each sample.
struct Voice {
    source: Source,
    /// Samples until it begins, that it has gone on, and that it has in all.
    wait: u32,
    age: u32,
    long: u32,
    hz: f32,
    bend: f32,
    loud: f32,
    /// It comes up for the first `rise` samples, and goes down after.
    rise: u32,
    up: f32,
    down: f32,
    /// 0 to 1, round and round.
    phase: f32,
    /// Of the band, whose tune may end before the note does.
    band: bool,
    /// What the end of its tune leaves of it.
    left: f32,
    fade: f32,
}

impl Voice {
    fn next(&mut self, noise: &[f32], rate: f32) -> f32 {
        if self.wait > 0 {
            self.wait -= 1;
            return 0.0;
        }
        let out = match &mut self.source {
            Source::Wave(Shape::Sine) => (self.phase * TAU).sin(),
            // From nothing, up first, as a sine goes.
            Source::Wave(Shape::Triangle) => 1.0 - 4.0 * ((self.phase + 0.25).fract() - 0.5).abs(),
            Source::Noise(filter) => {
                if self.age.is_multiple_of(STEP) {
                    filter.band_pass(self.hz, rate);
                }
                filter.run(noise[self.age as usize % noise.len()])
            }
        };
        let out = out * self.loud * self.left;
        self.phase = (self.phase + self.hz / rate).fract();
        self.hz *= self.bend;
        self.loud *= if self.age < self.rise {
            self.up
        } else {
            self.down
        };
        self.left *= self.fade;
        self.age += 1;
        out
    }

    fn is_over(&self) -> bool {
        self.age >= self.long
    }
}

struct Tune {
    map: Map,
    notes: Vec<Note>,
    timbre: Timbre,
    /// Samples.
    long: u64,
}

pub struct Synth {
    words: Receiver<Word>,
    rate: f32,
    noise: Vec<f32>,
    at: usize,
    voices: Vec<Voice>,
    /// Samples since the game's last word.
    since: u32,
    // Rolling.
    filter: Filter,
    loud: Eased,
    shut: Eased,
    ring: Eased,
    sing: Eased,
    hz: Eased,
    phase: f32,
    // The band: every world's tune, the one that plays, how far into it, and its next note.
    tunes: Vec<Tune>,
    playing: Option<usize>,
    into: u64,
    next: usize,
}

impl Synth {
    fn new(rate: f32, words: Receiver<Word>) -> Synth {
        let eased = |now, slow| Eased::new(now, slow, rate);
        let tune = |map| {
            let (notes, long) = notes(map);
            Tune {
                map,
                notes,
                timbre: timbre(map),
                long: (long * rate) as u64,
            }
        };
        Synth {
            words,
            rate,
            noise: noise((rate * 2.0) as usize),
            at: 0,
            voices: Vec::with_capacity(VOICES),
            since: 0,
            filter: Filter::default(),
            loud: eased(0.0, 0.04),
            shut: eased(200.0, 0.05),
            ring: eased(1.0, 0.05),
            sing: eased(0.0, 0.06),
            hz: eased(440.0, 0.08),
            phase: 0.0,
            tunes: Map::ALL.into_iter().map(tune).collect(),
            playing: None,
            into: 0,
            next: 0,
        }
    }

    /// Fills `out` with what is heard next, the same in each of its `channels`.
    pub fn fill<T: Copy>(&mut self, out: &mut [T], channels: usize, of: impl Fn(f32) -> T) {
        while let Ok(word) = self.words.try_recv() {
            match word {
                Word::Frame(now, tune) => {
                    self.since = 0;
                    (self.loud.to, self.sing.to) = (now.loud, now.sing);
                    (self.shut.to, self.ring.to, self.hz.to) = (now.shut, now.ring, now.hz);
                    self.go_on_with(tune);
                }
                Word::Strike(s) => self.strike(s),
            }
        }
        for frame in out.chunks_mut(channels.max(1)) {
            frame.fill(of(self.sample()));
        }
    }

    fn sample(&mut self) -> f32 {
        self.since = self.since.saturating_add(1);
        if self.since as f32 > ASLEEP * self.rate {
            (self.loud.to, self.sing.to) = (0.0, 0.0);
        } else {
            self.conduct();
        }
        let (loud, shut, ring) = (self.loud.next(), self.shut.next(), self.ring.next());
        if self.at.is_multiple_of(STEP as usize) {
            self.filter.low_pass(shut, ring, self.rate);
        }
        let mut out = self.filter.run(self.noise[self.at]) * loud;
        self.at = (self.at + 1) % self.noise.len();
        out += (self.phase * TAU).sin() * self.sing.next();
        self.phase = (self.phase + self.hz.next() / self.rate).fract();
        for v in &mut self.voices {
            out += v.next(&self.noise, self.rate);
        }
        self.voices.retain(|v| !v.is_over());
        (out * ALL).clamp(-1.0, 1.0)
    }

    /// Goes on with the tune of `map`, or with none: the last one's notes fade out.
    fn go_on_with(&mut self, map: Option<Map>) {
        let playing = map.and_then(|m| self.tunes.iter().position(|t| t.map == m));
        if playing == self.playing {
            return;
        }
        (self.playing, self.into, self.next) = (playing, 0, 0);
        let fade = (-1.0 / (0.15 * self.rate)).exp();
        for v in self.voices.iter_mut().filter(|v| v.band) {
            v.fade = fade;
        }
    }

    /// Plays the notes that are due, and goes round at the end.
    fn conduct(&mut self) {
        let Some(playing) = self.playing else { return };
        while let Some(note) = self.tunes[playing].notes.get(self.next).copied() {
            if (note.at * self.rate) as u64 > self.into {
                break;
            }
            self.next += 1;
            for wave in waves(&note, self.tunes[playing].timbre) {
                self.wave(wave);
            }
        }
        self.into += 1;
        if self.into >= self.tunes[playing].long {
            (self.into, self.next) = (0, 0);
        }
    }

    fn strike(&mut self, s: Strike) {
        let long = (s.long * self.rate).max(1.0);
        self.add(Voice {
            source: match s.made {
                Made::Note => Source::Wave(Shape::Sine),
                Made::Puff => Source::Noise(Filter::default()),
            },
            wait: (s.after * self.rate) as u32,
            age: 0,
            long: long as u32,
            hz: s.from,
            bend: (s.to / s.from).powf(1.0 / long),
            loud: s.loud,
            rise: 0,
            up: 1.0,
            down: (QUIET / s.loud).powf(1.0 / long),
            phase: 0.0,
            band: false,
            left: 1.0,
            fade: 1.0,
        });
    }

    fn wave(&mut self, w: Wave) {
        let (rise, long) = ((RISE * self.rate).max(1.0), (w.long * self.rate).max(1.0));
        let most = w.loud.max(QUIET);
        self.add(Voice {
            source: Source::Wave(w.shape),
            wait: 0,
            age: 0,
            long: (rise + long) as u32,
            hz: w.hz,
            bend: 1.0,
            loud: QUIET,
            rise: rise as u32,
            up: (most / QUIET).powf(1.0 / rise.floor()),
            down: (QUIET / most).powf(1.0 / long),
            phase: 0.0,
            band: true,
            left: BAND,
            fade: 1.0,
        });
    }

    fn add(&mut self, v: Voice) {
        if self.voices.len() < VOICES {
            self.voices.push(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use marbles::run::Hit;
    use marbles::sim::Ground;

    const RATE: f32 = 48_000.0;

    /// `seconds` of it, with a word from the game sixty times in each while it is awake.
    fn hear(p: &Player, s: &mut Synth, sound: &Sound, tune: Option<Map>, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0; (seconds * RATE) as usize];
        for frame in out.chunks_mut(800) {
            p.play(sound, tune);
            s.fill(frame, 1, |v| v);
        }
        out
    }

    fn loud(of: &[f32]) -> f32 {
        (of.iter().map(|v| v * v).sum::<f32>() / of.len() as f32).sqrt()
    }

    /// Of `of`, how much is at `hz`: 1 for a plain wave of that pitch as loud as a wave gets.
    fn at(of: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in of.iter().enumerate() {
            let (sin, cos) =
                (f64::from(TAU) * f64::from(hz) * i as f64 / f64::from(RATE)).sin_cos();
            (re, im) = (re + f64::from(*v) * cos, im + f64::from(*v) * sin);
        }
        (re.hypot(im) * 2.0 / of.len() as f64) as f32
    }

    fn rolls(on: Ground, roll: f32) -> Sound {
        let mut sound = Sound::default();
        (sound.on, sound.roll) = (on, roll);
        sound
    }

    #[test]
    fn nothing_happening_is_silence() {
        let (p, mut s) = pair(RATE);
        assert_eq!(loud(&hear(&p, &mut s, &Sound::default(), None, 0.5)), 0.0);
    }

    #[test]
    fn faster_is_louder_and_only_glass_sings() {
        let on = |ground, roll| {
            let (p, mut s) = pair(RATE);
            hear(&p, &mut s, &rolls(ground, roll), None, 1.0).split_off(24_000)
        };
        let (slow, fast) = (on(Ground::Wood, 0.3), on(Ground::Wood, 1.0));
        assert!(loud(&fast) > 2.0 * loud(&slow) && loud(&slow) > 0.001);
        // At full speed it sings at 1600 Hz, at 0.07 of what there is.
        assert!((at(&on(Ground::Glass, 1.0), 1600.0) - 0.07 * ALL).abs() < 0.01);
        assert!(at(&fast, 1600.0) < 0.01);
    }

    #[test]
    fn a_hit_is_heard_at_once_by_how_hard_it_was_and_is_soon_over() {
        let knock = |hard| {
            let (p, mut s) = pair(RATE);
            let mut sound = Sound::default();
            sound.hits.push(Hit::Knock(hard));
            p.play(&sound, None);
            let mut out = vec![0.0; 9600];
            s.fill(&mut out, 1, |v| v);
            assert!(s.voices.is_empty());
            out
        };
        let (soft, hard) = (knock(0.1), knock(1.0));
        assert!(loud(&hard[..2400]) > 1.8 * loud(&soft[..2400]));
        assert!(loud(&soft[..2400]) > 0.02);
        assert_eq!(loud(&hard[6000..]), 0.0);
    }

    #[test]
    fn a_checkpoint_is_two_notes_going_up() {
        let (p, mut s) = pair(RATE);
        let mut sound = Sound::default();
        sound.hits.push(Hit::Checkpoint);
        p.play(&sound, None);
        let mut out = vec![0.0; 14_400];
        s.fill(&mut out, 1, |v| v);
        let (first, second) = (&out[..4320], &out[7200..]);
        assert!(at(first, 660.0) > 10.0 * at(first, 880.0).min(0.01));
        assert!(at(second, 880.0) > 4.0 * at(second, 660.0));
    }

    #[test]
    fn every_tune_goes_round_under_the_game_and_stops_when_told() {
        for map in Map::ALL {
            let (p, mut s) = pair(RATE);
            let long = notes(map).1;
            let once = hear(&p, &mut s, &Sound::default(), Some(map), long + 1.0);
            let start = loud(&once[..48_000]);
            assert!((0.005..0.2).contains(&start), "{map:?}: {start}");
            let most = once.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(most < 0.6, "{map:?} would drown the game: {most}");
            let round = loud(&once[once.len() - 48_000..]);
            assert!(round > 0.5 * start, "{map:?} goes round: {round}");
            hear(&p, &mut s, &Sound::default(), None, 1.5);
            assert!(loud(&hear(&p, &mut s, &Sound::default(), None, 0.1)) < 1e-4);
        }
    }

    #[test]
    fn a_game_asleep_is_quiet_and_its_tune_goes_on_from_there() {
        let (p, mut s) = pair(RATE);
        let roll = rolls(Ground::Glass, 1.0);
        hear(&p, &mut s, &roll, Some(Map::Glass), 2.0);
        let mut out = vec![0.0; 48_000 * 4];
        s.fill(&mut out, 1, |v| v);
        assert!(loud(&out[48_000 * 3..]) < 1e-4);
        let into = s.into;
        assert!(into as f32 > 1.9 * RATE && (into as f32) < 2.6 * RATE);
        assert!(loud(&hear(&p, &mut s, &roll, Some(Map::Glass), 1.0)) > 0.02);
        assert!(s.into > into);
    }

    #[test]
    fn everything_at_once_stays_in_bounds_and_a_flood_is_let_go() {
        let (p, mut s) = pair(44_100.0);
        let mut sound = rolls(Ground::Tin, 1.0);
        sound.hits = vec![Hit::Finish, Hit::Bell, Hit::Knock(1.0), Hit::Burst(1.0)];
        for _ in 0..400 {
            p.play(&sound, Some(Map::Magnet));
        }
        let mut out = vec![0.0; 88_200];
        s.fill(&mut out, 2, |v| v);
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        assert!(out.chunks(2).all(|f| f[0] == f[1]));
        assert!(s.voices.len() <= VOICES);
    }
}
