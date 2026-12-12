//! The sound of the game (card 9-19, W4): the impacts of a frame become voices of the audio
//! engine, panned by where they are seen from. The engine is mixed on a device's own thread
//! ([`start_on`]) or, with no device, in this thread one block a frame ([`GameAudio::mixed`]), so
//! a test or a headless run can hear what the game plays.

use crate::impact::{Impact, click, gain_of, pan_of};
use audio::bus::BusId;
use audio::device::{AudioRenderer, IAudioDevice};
use audio::engine::{AudioEngine, AudioProcessor, EngineConfig, EngineError, SoundHandle};
use audio::error::AudioError;
use audio::format::{ChannelLayout, StreamFormat, StreamRequest};
use audio::mixer::PlayParams;
use audio::sound::SoundError;
use core::fmt;
use render::camera::PerspectiveCamera;

/// Voices, sounds and commands of the engine: a few more voices than impacts of a frame, so the
/// ring of a hit still sounding does not take the place of the next hit.
const ENGINE: EngineConfig = EngineConfig {
    max_voices: 24,
    max_sounds: 2,
    command_capacity: 64,
};
/// The rate of the in-thread mix, as that of the click.
const MIX_RATE: u32 = 48_000;
/// Video frames in a second: the in-thread mix renders one of them a frame.
const FRAMES_PER_SECOND: u32 = 60;
/// Audio frames in one video frame at [`MIX_RATE`].
const MIX_FRAMES: u32 = MIX_RATE / FRAMES_PER_SECOND;
/// Channels of the stereo mix.
const CHANNELS: usize = 2;
/// The largest sample the limiter looks at; a louder one is as loud as this (so the lift cannot
/// overflow).
const SAMPLE_BOUND: f32 = 1.0e6;
/// How steeply the limiter lifts a quiet sample: the slope at zero.
const LIMITER_SLOPE: f32 = 1.5;

/// Why the sound could not be set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// The device refused or is not there.
    Device(AudioError),
    /// The engine refused.
    Engine(EngineError),
    /// The click could not be made.
    Sound(SoundError),
}

impl SetupError {
    /// True when the trouble is the device: there is none, or it cannot be opened or started.
    /// The game can go on without sound then.
    #[must_use]
    pub fn is_device_error(&self) -> bool {
        matches!(self, Self::Device(_))
    }
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Device(e) => write!(f, "the audio device failed: {e}"),
            Self::Engine(e) => write!(f, "the audio engine refused: {e:?}"),
            Self::Sound(e) => write!(f, "the click is not valid: {e}"),
        }
    }
}

impl std::error::Error for SetupError {}

/// What one frame of sound did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Played {
    /// Impacts that became voices.
    pub played: u32,
    /// Impacts the engine refused (no free voice or a full command queue).
    pub failed: u32,
}

/// A sample kept strictly inside -1 to 1: a quiet one is lifted a little, a loud one is bent, so
/// the sum of many hits at once does not clip on the device. A sample that is not a number is
/// silence.
#[must_use]
pub fn soft_clip(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    let lifted = sample.clamp(-SAMPLE_BOUND, SAMPLE_BOUND) * LIMITER_SLOPE;
    lifted / (1.0 + lifted.abs())
}

/// Wraps a renderer and soft-clips what it writes. It runs on the device's thread: no allocation,
/// no lock, a pass over the block.
pub struct Limited<R>(pub R);

impl<R: AudioRenderer> AudioRenderer for Limited<R> {
    fn render(&mut self, out: &mut [f32], frames: u32) {
        self.0.render(out, frames);
        for sample in out.iter_mut() {
            *sample = soft_clip(*sample);
        }
    }
}

/// The mix done in this thread: the processor, one block, and the loudest sample heard so far.
struct Mixed {
    processor: Limited<AudioProcessor>,
    block: Vec<f32>,
    block_peak: f32,
    peak: f32,
}

/// The game side of the sound.
pub struct GameAudio {
    engine: AudioEngine,
    click: SoundHandle,
    mixed: Option<Mixed>,
}

impl GameAudio {
    /// The engine for a stream of `format`, and the processor a device is to call. The caller
    /// gives the processor to the device.
    ///
    /// # Errors
    /// [`SetupError`] when the engine or the click cannot be made.
    pub fn new(format: StreamFormat) -> Result<(Self, AudioProcessor), SetupError> {
        let (mut engine, processor) =
            audio::engine::engine(format, ENGINE).map_err(SetupError::Engine)?;
        let sound = click().map_err(SetupError::Sound)?;
        let click = engine.register_sound(sound).map_err(SetupError::Engine)?;
        Ok((
            Self {
                engine,
                click,
                mixed: None,
            },
            processor,
        ))
    }

    /// An engine mixed in this thread, one video frame of sound per call of [`Self::play`]: no
    /// device, nothing is heard, the loudest sample is kept.
    ///
    /// # Errors
    /// [`SetupError`] when the engine or the click cannot be made.
    pub fn mixed() -> Result<Self, SetupError> {
        let (mut audio, processor) = Self::new(StreamFormat {
            sample_rate: MIX_RATE,
            layout: ChannelLayout::Stereo,
            max_block_frames: MIX_FRAMES.next_power_of_two(),
        })?;
        audio.mixed = Some(Mixed {
            processor: Limited(processor),
            block: vec![0.0; MIX_FRAMES as usize * CHANNELS],
            block_peak: 0.0,
            peak: 0.0,
        });
        Ok(audio)
    }

    /// Plays the impacts of a frame, seen from `camera`; with the in-thread mix, mixes one video
    /// frame of sound. Frees the voices that ended first.
    pub fn play(&mut self, impacts: &[Impact], camera: &PerspectiveCamera) -> Played {
        let mut report = Played::default();
        while self.engine.poll_finished().is_some() {}
        for impact in impacts {
            let params = PlayParams {
                gain: gain_of(impact.jolt),
                pan: pan_of(impact.at, camera),
                pitch: 1.0,
                looping: false,
                bus: BusId::MASTER,
            };
            match self.engine.play(self.click, params) {
                Ok(_) => report.played += 1,
                Err(_) => report.failed += 1,
            }
        }
        if let Some(mixed) = &mut self.mixed {
            mixed.processor.render(&mut mixed.block, MIX_FRAMES);
            mixed.block_peak = mixed.block.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
            mixed.peak = mixed.peak.max(mixed.block_peak);
        }
        report
    }

    /// The loudest sample of the last block mixed in this thread; zero with a device.
    #[must_use]
    pub fn block_peak(&self) -> f32 {
        self.mixed.as_ref().map_or(0.0, |m| m.block_peak)
    }

    /// The loudest sample mixed in this thread so far; zero with a device.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.mixed.as_ref().map_or(0.0, |m| m.peak)
    }

    /// The last block mixed in this thread, interleaved left and right; empty with a device.
    #[must_use]
    pub fn block(&self) -> &[f32] {
        self.mixed.as_ref().map_or(&[], |m| &m.block)
    }
}

/// Opens `device` at its own rate, makes the engine for the format it gives and starts it. The
/// device then calls the mixer on its thread; the caller stops it when the game ends.
///
/// # Errors
/// [`SetupError`]; [`SetupError::is_device_error`] when the device is the trouble.
pub fn start_on(device: &mut dyn IAudioDevice) -> Result<GameAudio, SetupError> {
    let format = device
        .open(StreamRequest::native_stereo())
        .map_err(SetupError::Device)?;
    let (audio, processor) = GameAudio::new(format)?;
    device
        .start(Box::new(Limited(processor)))
        .map_err(SetupError::Device)?;
    Ok(audio)
}

#[cfg(test)]
mod tests;
