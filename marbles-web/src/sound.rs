//! Makes the game's sounds (`marbles-sound` says what each is made of) with the browser's own
//! audio, so there is nothing to download.

use marbles::course::Map;
use marbles::run::Sound;
use marbles_sound::{noise, rolling, strikes, Made, Strike, ALL, QUIET};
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

impl Speaker {
    /// Call inside a tap, or the browser keeps it silent.
    pub fn new() -> Result<Speaker, JsValue> {
        let ctx = AudioContext::new()?;
        let rate = ctx.sample_rate();
        let n = (rate * 2.0) as u32;
        let buffer = ctx.create_buffer(1, n, rate)?;
        buffer.copy_to_channel(&noise(n as usize), 0)?;

        let out = ctx.create_gain()?;
        out.gain().set_value(ALL);
        out.connect_with_audio_node(&ctx.destination())?;
        let tone = ctx.create_biquad_filter()?;
        tone.set_type(BiquadFilterType::Lowpass);
        tone.frequency().set_value(200.0);
        let roll = ctx.create_gain()?;
        roll.gain().set_value(0.0);
        let source = ctx.create_buffer_source()?;
        source.set_buffer(Some(&buffer));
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
            noise: buffer,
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
        let rolls = rolling(sound);
        // A sound that cannot be made is a sound not heard; the game goes on.
        let _ = self.roll.gain().set_target_at_time(rolls.loud, now, 0.04);
        let _ = self
            .tone
            .frequency()
            .set_target_at_time(rolls.shut, now, 0.05);
        let _ = self.tone.q().set_target_at_time(rolls.ring, now, 0.05);
        let _ = self.sing.gain().set_target_at_time(rolls.sing, now, 0.06);
        let _ = self
            .voice
            .frequency()
            .set_target_at_time(rolls.hz, now, 0.08);
        for strike in sound.hits.iter().flat_map(|h| strikes(*h)) {
            let _ = self.strike(strike, now);
        }
    }

    fn strike(&self, s: Strike, now: f64) -> Result<(), JsValue> {
        let (at, long) = (now + f64::from(s.after), f64::from(s.long));
        match s.made {
            Made::Note => self.note(at, s.from, s.to, long, s.loud),
            Made::Puff => self.puff(at, s.from, s.to, long, s.loud),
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
