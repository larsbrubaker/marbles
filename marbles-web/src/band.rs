//! Plays a world's tune (`marbles::music`) with the browser's own oscillators, under the game's
//! sounds. Each frame it asks for what is due in the next moment, so a slow frame is not heard; a
//! tune goes round until another is asked for, and fades out when none is.

use marbles::course::Map;
use marbles::music::{notes, timbre, Note, Timbre};
use marbles_sound::{waves, Shape, Wave, BAND, QUIET, RISE};
use wasm_bindgen::JsValue;
use web_sys::{AudioContext, GainNode, OscillatorType};

/// Seconds ahead that notes are asked for, and into a tune's start.
const AHEAD: f64 = 0.35;
const SOON: f64 = 0.08;

struct Playing {
    map: Map,
    notes: Vec<Note>,
    long: f64,
    timbre: Timbre,
    /// When this time round began, and how many of its notes have been asked for.
    from: f64,
    next: usize,
    out: GainNode,
}

#[derive(Default)]
pub struct Band {
    now: Option<Playing>,
}

impl Band {
    /// Goes on with the tune of `map`, or with none.
    pub fn play(&mut self, ctx: &AudioContext, to: &GainNode, map: Option<Map>) {
        if self.now.as_ref().map(|p| p.map) != map {
            if let Some(old) = self.now.take() {
                let _ = old
                    .out
                    .gain()
                    .set_target_at_time(0.0, ctx.current_time(), 0.15);
            }
            // With no music the game goes on.
            self.now = map.and_then(|m| Playing::new(ctx, to, m).ok());
        }
        if let Some(p) = &mut self.now {
            let _ = p.go_on(ctx);
        }
    }
}

impl Playing {
    fn new(ctx: &AudioContext, to: &GainNode, map: Map) -> Result<Playing, JsValue> {
        let out = ctx.create_gain()?;
        out.gain().set_value(BAND);
        out.connect_with_audio_node(to)?;
        let (notes, long) = notes(map);
        Ok(Playing {
            map,
            notes,
            long: f64::from(long),
            timbre: timbre(map),
            from: ctx.current_time() + SOON,
            next: 0,
            out,
        })
    }

    fn go_on(&mut self, ctx: &AudioContext) -> Result<(), JsValue> {
        let now = ctx.current_time();
        // The page slept: it goes on from here, not with everything missed at once.
        if now > self.from + self.long {
            (self.from, self.next) = (now + SOON, 0);
        }
        loop {
            let Some(note) = self.notes.get(self.next).copied() else {
                (self.from, self.next) = (self.from + self.long, 0);
                continue;
            };
            let at = self.from + f64::from(note.at);
            if at > now + AHEAD {
                return Ok(());
            }
            self.next += 1;
            if at >= now {
                self.strike(ctx, note, at)?;
            }
        }
    }

    fn strike(&self, ctx: &AudioContext, note: Note, at: f64) -> Result<(), JsValue> {
        waves(&note, self.timbre).try_for_each(|w| self.wave(ctx, w, at))
    }

    fn wave(&self, ctx: &AudioContext, w: Wave, at: f64) -> Result<(), JsValue> {
        let (rise, long) = (f64::from(RISE), f64::from(w.long));
        let gain = ctx.create_gain()?;
        // Up over a moment, or it clicks.
        gain.gain().set_value_at_time(QUIET, at)?;
        gain.gain()
            .exponential_ramp_to_value_at_time(w.loud.max(QUIET), at + rise)?;
        gain.gain()
            .exponential_ramp_to_value_at_time(QUIET, at + rise + long)?;
        gain.connect_with_audio_node(&self.out)?;
        let wave = ctx.create_oscillator()?;
        wave.set_type(match w.shape {
            Shape::Sine => OscillatorType::Sine,
            Shape::Triangle => OscillatorType::Triangle,
        });
        wave.frequency().set_value(w.hz);
        wave.connect_with_audio_node(&gain)?;
        wave.start_with_when(at)?;
        wave.stop_with_when(at + 0.01 + long)
    }
}
