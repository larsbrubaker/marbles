//! The way out to the speakers. The audio's own thread runs the synthesiser and nothing else.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig, StreamError};
use marbles::course::Map;
use marbles::run::Sound;
use marbles_sound::synth::{pair, Player, Synth};

/// How long until another try, with no speakers or those there were gone.
const RETRY: Duration = Duration::from_secs(2);

pub struct Speaker {
    /// It plays for as long as the stream is kept.
    on: Option<(Stream, Player)>,
    lost: Arc<AtomicBool>,
    tried: Instant,
}

impl Speaker {
    /// With no speakers the game is silent, until there are some.
    pub fn new() -> Speaker {
        let lost = Arc::new(AtomicBool::new(false));
        let on = match open(Arc::clone(&lost)) {
            Ok(on) => Some(on),
            Err(why) => {
                eprintln!("marbles: no sound: {why}");
                None
            }
        };
        Speaker {
            on,
            lost,
            tried: Instant::now(),
        }
    }

    pub fn play(&mut self, sound: &Sound, tune: Option<Map>) {
        let gone = self.on.is_none() || self.lost.load(Relaxed);
        if gone && self.tried.elapsed() > RETRY {
            // The old stream lets go of the device first.
            self.on = None;
            *self = Speaker::new();
        }
        if let Some((_, player)) = &self.on {
            player.play(sound, tune);
        }
    }
}

fn open(lost: Arc<AtomicBool>) -> Result<(Stream, Player), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    let (player, synth) = pair(config.sample_rate as f32);
    let start = match supported.sample_format() {
        SampleFormat::F32 => run::<f32>,
        SampleFormat::I16 => run::<i16>,
        SampleFormat::I32 => run::<i32>,
        SampleFormat::U16 => run::<u16>,
        other => return Err(format!("unsupported sample format {other}")),
    };
    let stream = start(&device, &config, synth, lost).map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, player))
}

fn run<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut synth: Synth,
    lost: Arc<AtomicBool>,
) -> Result<Stream, cpal::BuildStreamError> {
    let channels = usize::from(config.channels);
    device.build_output_stream(
        config,
        move |out: &mut [T], _| synth.fill(out, channels, T::from_sample),
        move |error| {
            // The rest are passing glitches; these end the stream.
            if matches!(
                error,
                StreamError::DeviceNotAvailable | StreamError::StreamInvalidated
            ) {
                lost.store(true, Relaxed);
            }
        },
        None,
    )
}
