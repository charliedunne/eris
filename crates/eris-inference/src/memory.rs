//! Memory pre-check before processing (spec: compute-backends —
//! "memory pre-check before processing long songs", "comprehensible
//! messages on insufficient memory").

use eris_core::error::ErisError;

/// Estimate of the peak memory a processing run will need.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryEstimate {
    /// Size of the model weights file in bytes.
    pub model_bytes: u64,
    /// Chunk length in samples the model processes at once.
    pub chunk_samples: usize,
    /// Audio sample rate (Hz).
    pub sample_rate: u32,
    /// Channel count of the working audio.
    pub channels: u16,
    /// Runtime overhead multiplier (session state, intermediate
    /// activations, ORT arena).
    pub runtime_overhead_multiplier: f32,
}

impl MemoryEstimate {
    /// Estimates the peak memory in bytes.
    ///
    /// Model weights plus an activation estimate proportional to the
    /// chunk size, scaled by the runtime overhead multiplier.
    #[must_use]
    pub fn estimated_peak_bytes(&self) -> u64 {
        let audio_bytes = (self.chunk_samples * usize::from(self.channels) * 4) as u64; // f32
        let activations_bytes = audio_bytes.saturating_mul(8); // heuristic: 8x chunk
        let base = self.model_bytes.saturating_add(activations_bytes);
        (base as f64 * f64::from(self.runtime_overhead_multiplier)) as u64
    }
}

const MIB: u64 = 1024 * 1024;

/// Pre-checks available memory against an estimate.
///
/// # Errors
///
/// Returns [`ErisError::InsufficientMemory`] with a comprehensible
/// message proposing segmented processing when the estimate exceeds the
/// available memory.
pub fn pre_check(estimate: &MemoryEstimate, available_bytes: u64) -> Result<(), ErisError> {
    let peak = estimate.estimated_peak_bytes();
    if peak > available_bytes {
        return Err(ErisError::InsufficientMemory {
            detail: format!(
                "estimated peak {} MiB exceeds available {} MiB; enable segmented processing or close other applications",
                peak / MIB,
                available_bytes / MIB
            ),
        });
    }
    Ok(())
}
