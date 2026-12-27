//! Every sound, made from noise and sine waves by the browser's own audio, so there is nothing
//! to download. Rolling is one endless noise through a low-pass filter: faster is louder and
//! brighter. The rest are short: a knock is a thud and a click, by how hard it hit.

use marbles::course::Map;
use marbles::run::{Hit, Sound};
use marbles::sim::Ground;
use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioContext, AudioContextState, BiquadFilterNode, BiquadFilterType, GainNode,
    OscillatorNode, OscillatorType,
};

use crate::band::Band;

pub struct Speaker {
    ctx: AudioContext,
    out: GainNode,
    noise: AudioBuffer,
    roll: GainNode,
    tone: BiquadFilterNode,
    /// One clear note, for glass.
    sing: GainNode,
    voice: OscillatorNode,
    band: Band,
}

/// The shortest a faded sound's volume goes: an exponential fade cannot reach nothing.
const QUIET: f32 = 0.0005;

impl Speaker {
    /// Call inside a tap, or the browser keeps it silent.
    pub fn new() -> Result<Speaker, JsValue> {
        let ctx = AudioContext::new()?;
        let rate = ctx.sample_rate();
        let n = (rate * 2.0) as u32;
        let noise = ctx.create_buffer(1, n, rate)?;
        // Half white, half slow wandering: a hard ball on wood rather than a hiss. It is only
        // heard, so any random numbers will do.
        let (mut seed, mut slow) = (0x2545_F491u32, 0.0f32);
        let samples: Vec<f32> = (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                slow = slow * 0.985 + white * 0.12;
                (white * 0.3 + slow * 0.7).clamp(-1.0, 1.0)
            })
            .collect();
        noise.copy_to_channel(&samples, 0)?;

        let out = ctx.create_gain()?;
        out.gain().set_value(0.8);
        out.connect_with_audio_node(&ctx.destination())?;
        let tone = ctx.create_biquad_filter()?;
        tone.set_type(BiquadFilterType::Lowpass);
        tone.frequency().set_value(200.0);
        let roll = ctx.create_gain()?;
        roll.gain().set_value(0.0);
        let source = ctx.create_buffer_source()?;
        source.set_buffer(Some(&noise));
        source.set_loop(true);
        source.connect_with_audio_node(&tone)?;
        tone.connect_with_audio_node(&roll)?;
        roll.connect_with_audio_node(&out)?;
        source.start()?;
        let sing = ctx.create_gain()?;
        sing.gain().set_value(0.0);
        let voice = ctx.create_oscillator()?;
        voice.set_type(OscillatorType::Sine);
        voice.connect_with_audio_node(&sing)?;
        sing.connect_with_audio_node(&out)?;
        voice.start()?;
        Ok(Speaker {
            ctx,
            out,
            noise,
            roll,
            tone,
            sing,
            voice,
            band: Band::default(),
        })
    }

    /// Starts again after the phone has been locked or another app has had the sound.
    pub fn wake(&self) {
        if self.ctx.state() != AudioContextState::Running {
            // It answers when it has; there is nothing to do if it can't.
            let _ = self.ctx.resume();
        }
    }

    /// This frame's sounds, over the tune of `tune`.
    pub fn play(&mut self, sound: &Sound, tune: Option<Map>) {
        self.band.play(&self.ctx, &self.out, tune);
        let now = self.ctx.current_time();
        let fast = sound.roll;
        // A sound that cannot be made is a sound not heard; the game goes on.
        // Wood rumbles, tin rattles at a pitch of its own, and glass hardly does but sings.
        let (low, high, ring, hiss, sing) = match sound.on {
            Ground::Wood => (160.0, 1700.0, 0.7, 0.7, 0.0),
            Ground::Tin => (620.0, 1500.0, 9.0, 0.42, 0.0),
            Ground::Glass => (300.0, 900.0, 1.5, 0.3, 0.07),
        };
        let _ = self
            .roll
            .gain()
            .set_target_at_time(fast.powf(1.3) * hiss, now, 0.04);
        let _ = self
            .tone
            .frequency()
            .set_target_at_time(low + high * fast * fast, now, 0.05);
        let _ = self.tone.q().set_target_at_time(ring, now, 0.05);
        let _ = self.sing.gain().set_target_at_time(fast * sing, now, 0.06);
        let _ = self
            .voice
            .frequency()
            .set_target_at_time(700.0 + 900.0 * fast, now, 0.08);
        for hit in &sound.hits {
            let _ = self.hit(*hit, now);
        }
    }

    fn hit(&self, hit: Hit, now: f64) -> Result<(), JsValue> {
        match hit {
            Hit::Knock(hard) => {
                self.note(now, 210.0, 90.0, 0.12, 0.25 + 0.6 * hard)?;
                self.puff(now, 2600.0, 900.0, 0.05, 0.15 + 0.5 * hard)
            }
            Hit::Burst(share) => {
                self.puff(now, 500.0, 2600.0, 0.28, 0.35 + 0.4 * share)?;
                self.note(now, 180.0, 420.0 + 200.0 * share, 0.2, 0.25)
            }
            Hit::Tick(near) => {
                self.puff(now, 3200.0, 1800.0, 0.03, 0.2 + 0.3 * near)?;
                self.note(now, 900.0 + 700.0 * near, 600.0, 0.05, 0.12 + 0.14 * near)
            }
            Hit::Fell => self.note(now, 520.0, 110.0, 0.7, 0.3),
            Hit::Checkpoint => {
                self.note(now, 660.0, 660.0, 0.14, 0.2)?;
                self.note(now + 0.09, 880.0, 880.0, 0.22, 0.2)
            }
            Hit::Bell => {
                // Two strokes, each a bell's own notes, which are not quite in tune.
                for (i, hz) in [784.0f32, 622.0].into_iter().enumerate() {
                    let at = now + 0.32 * i as f64;
                    for (over, loud) in [(1.0, 0.3), (2.0, 0.16), (2.4, 0.12), (4.1, 0.07)] {
                        self.note(at, hz * over, hz * over, 1.1 / f64::from(over), loud)?;
                    }
                }
                Ok(())
            }
            Hit::Finish => {
                for (i, hz) in [523.0, 659.0, 784.0, 1047.0].into_iter().enumerate() {
                    self.note(now + 0.11 * i as f64, hz, hz, 0.35, 0.25)?;
                }
                Ok(())
            }
        }
    }

    /// A gain that starts at `loud` at `at` and fades out over `long` seconds.
    fn fade(&self, at: f64, long: f64, loud: f32) -> Result<GainNode, JsValue> {
        let gain = self.ctx.create_gain()?;
        gain.gain().set_value_at_time(loud, at)?;
        gain.gain()
            .exponential_ramp_to_value_at_time(QUIET, at + long)?;
        gain.connect_with_audio_node(&self.out)?;
        Ok(gain)
    }

    fn note(&self, at: f64, from: f32, to: f32, long: f64, loud: f32) -> Result<(), JsValue> {
        let wave = self.ctx.create_oscillator()?;
        wave.set_type(OscillatorType::Sine);
        wave.frequency().set_value_at_time(from, at)?;
        wave.frequency()
            .exponential_ramp_to_value_at_time(to, at + long)?;
        let fade = self.fade(at, long, loud)?;
        wave.connect_with_audio_node(&fade)?;
        wave.start_with_when(at)?;
        wave.stop_with_when(at + long)
    }

    fn puff(&self, at: f64, from: f32, to: f32, long: f64, loud: f32) -> Result<(), JsValue> {
        let source = self.ctx.create_buffer_source()?;
        source.set_buffer(Some(&self.noise));
        let tone = self.ctx.create_biquad_filter()?;
        tone.set_type(BiquadFilterType::Bandpass);
        tone.frequency().set_value_at_time(from, at)?;
        tone.frequency()
            .exponential_ramp_to_value_at_time(to, at + long)?;
        source.connect_with_audio_node(&tone)?;
        let fade = self.fade(at, long, loud)?;
        tone.connect_with_audio_node(&fade)?;
        source.start_with_when(at)?;
        source.stop_with_when(at + long)
    }
}
