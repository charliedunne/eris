//! Verification tests for segmentation continuity (spec:
//! compute-backends — "segmentation without continuity loss").

use eris_inference::segment::{SegmentationConfig, plan_segments, process_segmented, reassemble};

/// Identity processing: reassembly must reproduce the original signal
/// exactly (no gaps, clicks, or misalignment at boundaries).
#[test]
fn identity_reassembly_is_exact() {
    let cfg = SegmentationConfig::new(1024, 128);
    let signal: Vec<f32> = (0..5000).map(|i| ((i as f32) * 0.01).sin()).collect();

    let out = process_segmented(&signal, &cfg, |chunk| chunk.to_vec());

    assert_eq!(out.len(), signal.len(), "duration must be preserved");
    for (i, (&a, &b)) in out.iter().zip(signal.iter()).enumerate() {
        assert!((a - b).abs() < 1e-6, "sample {i} deviates: {} vs {}", a, b);
    }
}

/// Linear processing (gain): reassembly must reproduce gain * signal
/// exactly — weights sum to 1 across overlaps.
#[test]
fn linear_reassembly_is_exact() {
    let cfg = SegmentationConfig::new(512, 64);
    let signal: Vec<f32> = (0..2048).map(|i| (i as f32) * 0.001).collect();

    let out = process_segmented(&signal, &cfg, |chunk| {
        chunk.iter().map(|s| s * 0.5).collect()
    });

    for (i, (&a, &b)) in out.iter().zip(signal.iter()).enumerate() {
        assert!(
            (a - b * 0.5).abs() < 1e-6,
            "sample {i} deviates: {} vs {}",
            a,
            b * 0.5
        );
    }
}

/// Coverage: segments cover the whole signal with no gaps.
#[test]
fn segments_cover_every_sample() {
    let cfg = SegmentationConfig::new(1000, 100);
    let total = 4321;
    let segments = plan_segments(total, &cfg);

    assert!(!segments.is_empty());
    assert_eq!(segments.first().unwrap().start, 0);
    assert_eq!(segments.last().unwrap().end, total);
    // Contiguous, ordered, overlapping or adjacent.
    for w in segments.windows(2) {
        assert!(w[1].start <= w[0].end, "gap between segments");
    }
}

/// A track shorter than one chunk is a single segment.
#[test]
fn short_track_is_single_segment() {
    let cfg = SegmentationConfig::new(1024, 128);
    let segments = plan_segments(500, &cfg);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].start, 0);
    assert_eq!(segments[0].end, 500);
}

/// Reassembly respects explicit chunk lengths (API contract).
#[test]
fn reassemble_matches_segment_spans() {
    let cfg = SegmentationConfig::new(256, 32);
    let segments = plan_segments(600, &cfg);
    let chunks: Vec<Vec<f32>> = segments
        .iter()
        .map(|s| vec![1.0; s.end - s.start])
        .collect();
    let out = reassemble(&chunks, &segments);
    assert_eq!(out.len(), 600);
    // Identity on constant input: every sample equals 1.0.
    assert!(out.iter().all(|&v| (v - 1.0).abs() < 1e-6));
}
