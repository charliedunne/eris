//! Segmentation of long tracks into model-native chunks with
//! continuity-preserving reassembly (spec: compute-backends).
//!
//! Segments overlap by a context window; reassembly blends overlapping
//! regions with complementary linear weights so that:
//! - coverage is complete (no gaps),
//! - reconstruction is exact for identity/linear per-chunk processing
//!   (weights sum to 1 everywhere),
//! - boundaries are smooth (no clicks/misalignment).

/// Configuration for chunked processing of long tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentationConfig {
    /// Model-native chunk length in samples.
    pub chunk_samples: usize,
    /// Context (overlap) carried on each side of a chunk, in samples.
    /// Must be `< chunk_samples / 2`.
    pub context_samples: usize,
}

impl SegmentationConfig {
    /// Creates a config, panicking on nonsensical values.
    ///
    /// # Panics
    ///
    /// Panics if `chunk_samples == 0` or `context_samples >= chunk_samples / 2`.
    #[must_use]
    pub fn new(chunk_samples: usize, context_samples: usize) -> Self {
        assert!(chunk_samples > 0, "chunk_samples must be > 0");
        assert!(
            context_samples < chunk_samples / 2,
            "context_samples must be < chunk_samples / 2"
        );
        Self {
            chunk_samples,
            context_samples,
        }
    }

    /// Hop between consecutive segments (samples).
    #[must_use]
    pub fn hop(&self) -> usize {
        self.chunk_samples - 2 * self.context_samples
    }
}

/// One processing segment: the half-open sample range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// First sample index (inclusive).
    pub start: usize,
    /// One past the last sample index (exclusive).
    pub end: usize,
}

/// Plans the segments covering `total_samples` with the given config.
///
/// Coverage is complete: every sample belongs to at least one segment.
///
/// # Panics
///
/// Panics if `total_samples == 0`.
#[must_use]
pub fn plan_segments(total_samples: usize, cfg: &SegmentationConfig) -> Vec<Segment> {
    assert!(total_samples > 0, "total_samples must be > 0");
    if total_samples <= cfg.chunk_samples {
        return vec![Segment {
            start: 0,
            end: total_samples,
        }];
    }

    let hop = cfg.hop();
    let mut segments = Vec::new();
    let mut start = 0usize;
    while start < total_samples {
        let end = (start + cfg.chunk_samples).min(total_samples);
        segments.push(Segment { start, end });
        if end == total_samples {
            break;
        }
        start += hop;
    }
    segments
}

/// Computes the reassembly weight for the sample at `pos` belonging to
/// the segment at index `index` of `segments`.
///
/// Weights are complementary (sum to 1 across overlapping segments):
/// incoming side ramps 0 -> 1, outgoing side ramps 1 -> 0.
fn weight_at(segments: &[Segment], index: usize, pos: usize) -> f32 {
    let seg = segments[index];

    // Left overlap with the previous segment (this one is the incoming side).
    if index > 0 {
        let prev_end = segments[index - 1].end;
        if pos < prev_end {
            let overlap = (prev_end - seg.start) as f32;
            if overlap > 0.0 {
                let t = (pos - seg.start) as f32 / overlap;
                return t;
            }
        }
    }

    // Right overlap with the next segment (this one is the outgoing side).
    if index + 1 < segments.len() {
        let next_start = segments[index + 1].start;
        if pos >= next_start {
            let overlap = (seg.end - next_start) as f32;
            if overlap > 0.0 {
                let t = (pos - next_start) as f32 / overlap;
                return 1.0 - t;
            }
        }
    }

    1.0
}

/// Reassembles per-segment outputs into the full-length signal.
///
/// `chunks[i]` must contain exactly `segments[i].end - segments[i].start`
/// samples (the processed output for that segment's span).
///
/// # Panics
///
/// Panics if a chunk's length does not match its segment's span.
#[must_use]
pub fn reassemble(chunks: &[Vec<f32>], segments: &[Segment]) -> Vec<f32> {
    assert_eq!(chunks.len(), segments.len(), "chunks/segments mismatch");
    let total = segments.last().map(|s| s.end).unwrap_or(0);
    let mut out = vec![0.0f32; total];

    for (index, (chunk, seg)) in chunks.iter().zip(segments).enumerate() {
        let span = seg.end - seg.start;
        assert_eq!(chunk.len(), span, "chunk {index} length mismatch");
        for (j, &sample) in chunk.iter().enumerate() {
            let pos = seg.start + j;
            if pos < total {
                out[pos] += sample * weight_at(segments, index, pos);
            }
        }
    }
    out
}

/// Convenience: processes a signal in segments with `process` and
/// reassembles the result (the standard chunked-processing pipeline).
///
/// # Panics
///
/// Propagates panics from [`plan_segments`] and [`reassemble`].
#[must_use]
pub fn process_segmented(
    signal: &[f32],
    cfg: &SegmentationConfig,
    process: impl Fn(&[f32]) -> Vec<f32>,
) -> Vec<f32> {
    if signal.is_empty() {
        return Vec::new();
    }
    let segments = plan_segments(signal.len(), cfg);
    let chunks: Vec<Vec<f32>> = segments
        .iter()
        .map(|seg| process(&signal[seg.start..seg.end]))
        .collect();
    reassemble(&chunks, &segments)
}
