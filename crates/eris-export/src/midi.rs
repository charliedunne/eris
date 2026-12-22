//! MIDI export: Standard MIDI File (SMF) writing and the transcription
//! adapter interface (gated on verified models).
//!
//! The SMF writer is minimal but spec-conformant for note events
//! (format 1, one track, 480 ticks/quarter, 120 BPM). The adapter
//! interface is the late-connection point for real transcription models
//! (Basic Pitch, Kong piano) — export is gated on model verification
//! (integrity rule: no fake output).

use std::path::PathBuf;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::encoder;

/// One transcribed note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    /// MIDI pitch (0-127).
    pub pitch: u8,
    /// Start position in ticks.
    pub start_tick: u32,
    /// End position in ticks.
    pub end_tick: u32,
    /// Note velocity (1-127).
    pub velocity: u8,
}

/// Ticks per quarter note in exported files.
pub const TICKS_PER_QUARTER: u16 = 480;

/// A transcription backend producing MIDI notes from audio.
pub trait TranscriptionAdapter: Send + Sync {
    /// Adapter identifier.
    fn id(&self) -> &str;

    /// Whether the underlying model is installed, registered, and
    /// verified (fail-closed gating).
    fn is_model_verified(&self) -> bool;

    /// Transcribes audio into notes.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when transcription
    /// fails.
    fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        channels: u16,
    ) -> Result<Vec<Note>, ErisError>;
}

/// Encodes variable-length quantity (SMF delta times).
fn write_vl(out: &mut Vec<u8>, mut value: u32) {
    let mut stack = [0u8; 5];
    let mut n = 0;
    stack[n] = (value & 0x7f) as u8;
    n += 1;
    value >>= 7;
    while value > 0 {
        stack[n] = ((value & 0x7f) | 0x80) as u8;
        n += 1;
        value >>= 7;
    }
    for &b in stack[..n].iter().rev() {
        out.push(b);
    }
}

/// Writes notes as a Standard MIDI File (format 1, single track).
#[must_use]
pub fn write_smf(notes: &[Note]) -> Vec<u8> {
    // Build the event list: (tick, order, bytes). Order 0 = note-off
    // before note-on at the same tick.
    let mut events: Vec<(u32, u8, Vec<u8>)> = Vec::new();
    for note in notes {
        let pitch = note.pitch;
        events.push((note.end_tick, 0, vec![0x80, pitch, 0]));
        events.push((
            note.start_tick,
            1,
            vec![0x90, pitch, note.velocity.clamp(1, 127)],
        ));
    }
    events.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

    // Track data: tempo meta + events + end of track.
    let mut track: Vec<u8> = Vec::new();
    // Tempo: 120 BPM (500000 microseconds per quarter).
    track.push(0x00);
    track.extend_from_slice(&[0xff, 0x51, 0x03, 0x07, 0xa1, 0x20]);
    let mut last_tick = 0u32;
    for (tick, _, bytes) in &events {
        write_vl(&mut track, tick.saturating_sub(last_tick));
        last_tick = *tick;
        track.extend_from_slice(bytes);
    }
    track.push(0x00);
    track.extend_from_slice(&[0xff, 0x2f, 0x00]); // end of track

    // Assemble the file.
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // format 1
    out.extend_from_slice(&1u16.to_be_bytes()); // one track
    out.extend_from_slice(&TICKS_PER_QUARTER.to_be_bytes());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(track.len() as u32).to_be_bytes());
    out.extend_from_slice(&track);
    out
}

/// Exports transcribed MIDI for audio, gated on a verified model.
///
/// # Errors
///
/// - [`ErisError::IncompatibleFormat`]: the adapter's model is not
///   verified/installed (explanation provided; NO file is produced),
///   or transcription fails.
/// - [`ErisError::FileLocked`]: target locked by another application.
/// - [`ErisError::PermissionDenied`]: access problems.
pub fn export_transcribed_midi(
    ws: &Workspace,
    name: &str,
    adapter: &dyn TranscriptionAdapter,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<PathBuf, ErisError> {
    if !adapter.is_model_verified() {
        return Err(ErisError::IncompatibleFormat {
            detail: format!(
                "transcription model for adapter '{}' is not verified/installed; \
                 install and verify it explicitly to enable MIDI export (no fake output)",
                adapter.id()
            ),
        });
    }

    let notes = adapter.transcribe(samples, sample_rate, channels)?;
    let bytes = write_smf(&notes);

    let rel = std::path::Path::new("exports").join(format!("{name}.mid"));
    let target = ws.resolve_inside(&rel)?;
    encoder::write_locked(&target, &bytes)?;
    Ok(target)
}
