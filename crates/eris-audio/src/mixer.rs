//! Stem mixer: per-track gain and mute, mixed sample-aligned.
//!
//! Gain and mute state use atomics so the audio callback can render
//! without locks (real-time safety). Tracks are pre-loaded in memory
//! (workspace-sized) and mixed from the same transport position.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// One stem track in the mixer.
pub struct MixerTrack {
    /// Track display name (e.g. the stem category).
    pub name: String,
    samples: Vec<f32>,
    channels: u16,
    gain_bits: AtomicU32,
    muted: AtomicBool,
}

impl MixerTrack {
    fn new(name: String, samples: Vec<f32>, channels: u16) -> Self {
        Self {
            name,
            samples,
            channels,
            gain_bits: AtomicU32::new(1.0f32.to_bits()),
            muted: AtomicBool::new(false),
        }
    }

    fn gain(&self) -> f32 {
        f32::from_bits(self.gain_bits.load(Ordering::Relaxed))
    }

    fn set_gain(&self, gain: f32) {
        // Negative gains are meaningless; clamp to [0, +inf).
        self.gain_bits
            .store(gain.max(0.0).to_bits(), Ordering::Relaxed);
    }

    fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    fn frames(&self) -> usize {
        let ch = usize::from(self.channels);
        self.samples.len().checked_div(ch).unwrap_or(0)
    }
}

/// A synchronized multi-stem mixer with per-track gain and mute.
pub struct StemMixer {
    tracks: Vec<Arc<MixerTrack>>,
    sample_rate: u32,
    channels: u16,
}

impl StemMixer {
    /// Creates a mixer for the given format. All tracks must share this
    /// format (normalized at ingestion).
    #[must_use]
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            tracks: Vec::new(),
            sample_rate,
            channels,
        }
    }

    /// Adds a track (interleaved samples) and returns its index.
    pub fn add_track(&mut self, name: &str, samples: Vec<f32>, channels: u16) -> usize {
        self.tracks.push(Arc::new(MixerTrack::new(
            name.to_string(),
            samples,
            channels,
        )));
        self.tracks.len() - 1
    }

    /// Sets the linear gain of a track (clamped to >= 0).
    pub fn set_gain(&self, index: usize, gain: f32) {
        if let Some(track) = self.tracks.get(index) {
            track.set_gain(gain);
        }
    }

    /// Mutes or unmutes a track.
    pub fn set_muted(&self, index: usize, muted: bool) {
        if let Some(track) = self.tracks.get(index) {
            track.set_muted(muted);
        }
    }

    /// Returns the current gain of a track.
    #[must_use]
    pub fn gain(&self, index: usize) -> f32 {
        self.tracks.get(index).map_or(0.0, |t| t.gain())
    }

    /// Returns whether a track is muted.
    #[must_use]
    pub fn is_muted(&self, index: usize) -> bool {
        self.tracks.get(index).is_some_and(|t| t.is_muted())
    }

    /// Number of tracks.
    #[must_use]
    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    /// Mixer sample rate in Hz.
    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Mixer channel count.
    #[must_use]
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Renders `len_frames` frames starting at `start_frame`, summing
    /// all unmuted tracks at their gains (sample-aligned), clamped to
    /// [-1, 1]. Frames beyond a track's end contribute silence.
    #[must_use]
    pub fn render_range(&self, start_frame: usize, len_frames: usize) -> Vec<f32> {
        let ch = usize::from(self.channels);
        let mut out = vec![0.0f32; len_frames * ch];

        for track in &self.tracks {
            if track.is_muted() {
                continue;
            }
            let gain = track.gain();
            if gain == 0.0 {
                continue;
            }
            let tch = usize::from(track.channels);
            if tch != ch {
                // Format mismatch: skip rather than corrupt the mix.
                continue;
            }
            let tframes = track.frames();
            let end = (start_frame + len_frames).min(tframes);
            for f in start_frame..end {
                let offset = f * tch;
                for c in 0..ch {
                    out[(f - start_frame) * ch + c] += track.samples[offset + c] * gain;
                }
            }
        }

        for v in &mut out {
            *v = v.clamp(-1.0, 1.0);
        }
        out
    }
}
