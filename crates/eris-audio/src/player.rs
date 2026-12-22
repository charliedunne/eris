//! Player: transport controls (play/pause/stop/seek) over the stem
//! mixer, with cpal output wiring.
//!
//! The transport logic is device-agnostic and unit-testable; the cpal
//! layer reports the audio-device-unavailable error class instead of
//! failing silently (spec: player-mixer).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use eris_core::error::ErisError;

use crate::mixer::StemMixer;

/// Transport state of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportState {
    /// Stopped at the beginning.
    Stopped,
    /// Playing (position advancing).
    Playing,
    /// Paused (position retained).
    Paused,
}

impl TransportState {
    fn as_u8(self) -> u8 {
        match self {
            TransportState::Stopped => 0,
            TransportState::Playing => 1,
            TransportState::Paused => 2,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => TransportState::Playing,
            2 => TransportState::Paused,
            _ => TransportState::Stopped,
        }
    }
}

/// A synchronized player over a stem mixer.
pub struct Player {
    mixer: StemMixer,
    /// Transport position in frames (interleaved sample frames).
    position: AtomicUsize,
    state: AtomicU8,
}

impl Player {
    /// Creates a stopped player at position 0.
    #[must_use]
    pub fn new(mixer: StemMixer) -> Self {
        Self {
            mixer,
            position: AtomicUsize::new(0),
            state: AtomicU8::new(TransportState::Stopped.as_u8()),
        }
    }

    /// Returns the underlying mixer.
    #[must_use]
    pub fn mixer(&self) -> &StemMixer {
        &self.mixer
    }

    /// Current transport state.
    #[must_use]
    pub fn state(&self) -> TransportState {
        TransportState::from_u8(self.state.load(Ordering::Relaxed))
    }

    /// Current transport position in frames.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position.load(Ordering::Relaxed)
    }

    /// Starts (or resumes) playback.
    pub fn play(&self) {
        self.state
            .store(TransportState::Playing.as_u8(), Ordering::Relaxed);
    }

    /// Pauses playback, retaining the position.
    pub fn pause(&self) {
        self.state
            .store(TransportState::Paused.as_u8(), Ordering::Relaxed);
    }

    /// Stops playback and resets the position to the beginning.
    pub fn stop(&self) {
        self.position.store(0, Ordering::Relaxed);
        self.state
            .store(TransportState::Stopped.as_u8(), Ordering::Relaxed);
    }

    /// Seeks to the given frame position.
    pub fn seek(&self, frame: usize) {
        self.position.store(frame, Ordering::Relaxed);
    }

    /// Renders the next block of `frames` frames at the transport
    /// position and advances it (when playing). Not playing yields
    /// silence without advancing.
    ///
    /// NOTE: allocates per callback; the real-time path will move to a
    /// pre-allocated buffer in a later optimization pass.
    #[must_use]
    pub fn render_next_block(&self, frames: usize) -> Vec<f32> {
        let ch = usize::from(self.mixer.channels());
        if self.state() != TransportState::Playing {
            return vec![0.0; frames * ch];
        }
        let start = self.position.load(Ordering::Relaxed);
        let block = self.mixer.render_range(start, frames);
        self.position.store(start + frames, Ordering::Relaxed);
        block
    }

    /// Checks the default output device (name and format) without
    /// building a stream.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::AudioDeviceUnavailable`] when no usable
    /// default output device exists.
    pub fn check_audio_device(&self) -> Result<String, ErisError> {
        let host = cpal::default_host();
        let device =
            host.default_output_device()
                .ok_or_else(|| ErisError::AudioDeviceUnavailable {
                    device: "default output".to_string(),
                })?;
        let name = device
            .name()
            .map_err(|_| ErisError::AudioDeviceUnavailable {
                device: "default output".to_string(),
            })?;
        let config =
            device
                .default_output_config()
                .map_err(|_| ErisError::AudioDeviceUnavailable {
                    device: name.clone(),
                })?;
        Ok(format!(
            "{name} ({:?} @ {} Hz, {} ch)",
            config.sample_format(),
            config.sample_rate().0,
            config.channels()
        ))
    }

    /// Opens the default output stream, rendering this player's mixer.
    ///
    /// The stream keeps running across pause/stop (rendering silence),
    /// which keeps the transport simple and glitch-free at baseline.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::AudioDeviceUnavailable`] when no device or
    /// stream is available, or [`ErisError::IncompatibleFormat`] for an
    /// unsupported output sample format.
    pub fn open_output(this: &Arc<Player>) -> Result<cpal::Stream, ErisError> {
        let host = cpal::default_host();
        let device =
            host.default_output_device()
                .ok_or_else(|| ErisError::AudioDeviceUnavailable {
                    device: "default output".to_string(),
                })?;
        let config =
            device
                .default_output_config()
                .map_err(|_| ErisError::AudioDeviceUnavailable {
                    device: device.name().unwrap_or_else(|_| "unknown".to_string()),
                })?;

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => build_stream(&device, &config, this, |v| v),
            cpal::SampleFormat::I32 => build_stream(&device, &config, this, |v| {
                (v * 2147483647.0).clamp(-2147483648.0, 2147483647.0) as i32
            }),
            cpal::SampleFormat::I16 => build_stream(&device, &config, this, |v| {
                (v * 32767.0).clamp(-32768.0, 32767.0) as i16
            }),
            other => {
                return Err(ErisError::IncompatibleFormat {
                    detail: format!("unsupported output sample format: {other:?}"),
                });
            }
        }?;

        stream
            .play()
            .map_err(|e| ErisError::AudioDeviceUnavailable {
                device: format!("stream start failed: {e}"),
            })?;
        Ok(stream)
    }
}

/// Builds a typed cpal output stream rendering the player's mixer.
fn build_stream<S>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    player: &Arc<Player>,
    convert: impl Fn(f32) -> S + Send + Sync + Copy + 'static,
) -> Result<cpal::Stream, ErisError>
where
    S: cpal::SizedSample,
{
    let player = Arc::clone(player);
    let dev_ch = config.channels() as usize;
    let stream_config: cpal::StreamConfig = config.clone().into();

    let stream = device
        .build_output_stream(
            &stream_config,
            move |data: &mut [S], _: &cpal::OutputCallbackInfo| {
                let mixer_ch = usize::from(player.mixer().channels());
                let frames = data.len().checked_div(dev_ch).unwrap_or(0);
                let block = player.render_next_block(frames);
                for frame in 0..frames {
                    for c in 0..dev_ch {
                        // Channel mapping: duplicate mono, take min-side
                        // channel when downsampling (honest baseline).
                        let sc = c.min(mixer_ch.saturating_sub(1));
                        let v = block.get(frame * mixer_ch + sc).copied().unwrap_or(0.0);
                        data[frame * dev_ch + c] = convert(v);
                    }
                }
            },
            |err| {
                // Stream errors are surfaced, never silent.
                eprintln!("eris audio stream error: {err}");
            },
            None,
        )
        .map_err(|e| ErisError::AudioDeviceUnavailable {
            device: format!("output stream could not be built: {e}"),
        })?;
    Ok(stream)
}
