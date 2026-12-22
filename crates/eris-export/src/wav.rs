//! Minimal WAV (RIFF PCM 16-bit) writer.
//!
//! Baseline export format for verification runs; the full export
//! pipeline (mp3/ogg encoders, mix bounce) lands with the export
//! capability tasks.

use std::path::Path;

use eris_core::error::ErisError;

/// Encodes interleaved float32 samples as 16-bit PCM WAV bytes.
///
/// # Errors
///
/// Returns [`ErisError::IncompatibleFormat`] for invalid channel
/// counts.
pub fn wav_bytes_16bit(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<Vec<u8>, ErisError> {
    let ch = usize::from(channels);
    if ch == 0 {
        return Err(ErisError::IncompatibleFormat {
            detail: "channel count must be > 0".to_string(),
        });
    }

    let data_bytes: Vec<u8> = samples
        .iter()
        .flat_map(|&s| {
            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            (v as u16).to_le_bytes()
        })
        .collect();

    let mut out: Vec<u8> = Vec::with_capacity(44 + data_bytes.len());
    // RIFF header.
    let data_size = data_bytes.len() as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_size).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    // fmt chunk (PCM).
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // format: PCM
    out.extend_from_slice(&channels.to_le_bytes()); // u16!
    out.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * u32::from(channels) * 2;
    out.extend_from_slice(&byte_rate.to_le_bytes());
    let block_align = channels.saturating_mul(2); // u16
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    // data chunk.
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&data_bytes);
    Ok(out)
}

/// Writes interleaved float32 samples as a 16-bit PCM WAV file.
///
/// # Errors
///
/// Returns [`ErisError::PermissionDenied`] when the file cannot be
/// written, or [`ErisError::IncompatibleFormat`] for invalid channel
/// counts.
pub fn write_wav_16bit(
    path: &Path,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<(), ErisError> {
    let bytes = wav_bytes_16bit(samples, sample_rate, channels)?;
    std::fs::write(path, bytes).map_err(|_| ErisError::PermissionDenied {
        path: path.display().to_string(),
    })
}
