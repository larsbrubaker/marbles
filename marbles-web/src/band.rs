//! Plays a world's tune (`marbles::music`) with the browser's own oscillators, under the game's
//! sounds. Each frame it asks for what is due in the next moment, so a slow frame is not heard; a
//! tune goes round until another is asked for, and fades out when none is.

use marbles::course::Map;
use marbles::music::{notes, timbre, Note, Timbre, Voice};
use wasm_bindgen::JsValue;
use web_sys::{AudioContext, GainNode, OscillatorType};

/// Seconds ahead that notes are asked for, and into a tune's start.
const AHEAD: f64 = 0.35;
const SOON: f64 = 0.08;
/// How loud the band is under everything else.
const LOUD: f32 = 0.16;
const QUIET: f32 = 0.0005;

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
        out.gain().set_value(LOUD);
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
        let sine = OscillatorType::Sine;
        let long = f64::from(note.long);
        match note.voice {
            Voice::Lead => {
                let Timbre { over, loud, .. } = self.timbre;
                self.wave(ctx, sine, note.hz, at, long, note.loud)?;
                // Struck things lose their overtone first.
                self.wave(ctx, sine, note.hz * over, at, long * 0.4, note.loud * loud)
            }
            Voice::Pluck => self.wave(
                ctx,
                OscillatorType::Triangle,
                note.hz,
                at,
                long,
                note.loud * 0.6,
            ),
            Voice::Bass => {
                self.wave(ctx, sine, note.hz, at, long, note.loud)?;
                // What a phone's speaker has of it.
                self.wave(ctx, sine, note.hz * 2.0, at, long * 0.7, note.loud * 0.4)
            }
            Voice::Block => self.wave(ctx, sine, 1250.0, at, long, note.loud * 0.5),
        }
    }

    fn wave(
        &self,
        ctx: &AudioContext,
        kind: OscillatorType,
        hz: f32,
        at: f64,
        long: f64,
        loud: f32,
    ) -> Result<(), JsValue> {
        let gain = ctx.create_gain()?;
        // Up over a moment, or it clicks.
        gain.gain().set_value_at_time(QUIET, at)?;
        gain.gain()
            .exponential_ramp_to_value_at_time(loud.max(QUIET), at + 0.006)?;
        gain.gain()
            .exponential_ramp_to_value_at_time(QUIET, at + 0.006 + long)?;
        gain.connect_with_audio_node(&self.out)?;
        let wave = ctx.create_oscillator()?;
        wave.set_type(kind);
        wave.frequency().set_value(hz);
        wave.connect_with_audio_node(&gain)?;
        wave.start_with_when(at)?;
        wave.stop_with_when(at + 0.01 + long)
    }
}
