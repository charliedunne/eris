//! Verification tests for the memory pre-check (spec: compute-backends —
//! "memory pre-check" and "comprehensible messages on insufficient
//! memory").

use eris_core::error::ErisError;
use eris_inference::memory::{MemoryEstimate, pre_check};

/// Scenario: long track exceeds available memory — the insufficient-
/// memory error class is reported in plain language and segmentation is
/// proposed.
#[test]
fn insufficient_memory_reports_class_and_segmentation() {
    let estimate = MemoryEstimate {
        model_bytes: 400 * 1024 * 1024,
        chunk_samples: 44100 * 10,
        sample_rate: 44100,
        channels: 2,
        runtime_overhead_multiplier: 3.0,
    };
    let available = 512 * 1024 * 1024; // far below the estimate

    let err = pre_check(&estimate, available).expect_err("must report insufficient memory");
    assert!(matches!(err, ErisError::InsufficientMemory { .. }));
    let message = err.user_message().to_lowercase();
    assert!(message.contains("memory"));
    assert!(
        message.contains("segment"),
        "message must propose segmentation"
    );
}

/// Sufficient memory passes the pre-check.
#[test]
fn sufficient_memory_passes() {
    let estimate = MemoryEstimate {
        model_bytes: 40 * 1024 * 1024,
        chunk_samples: 44100,
        sample_rate: 44100,
        channels: 1,
        runtime_overhead_multiplier: 3.0,
    };
    let available = 8 * 1024 * 1024 * 1024;
    assert!(pre_check(&estimate, available).is_ok());
}

/// The peak estimate grows with model size and chunk size.
#[test]
fn peak_estimate_scales() {
    let small = MemoryEstimate {
        model_bytes: 40 * 1024 * 1024,
        chunk_samples: 44100,
        sample_rate: 44100,
        channels: 1,
        runtime_overhead_multiplier: 3.0,
    };
    let big = MemoryEstimate {
        model_bytes: 400 * 1024 * 1024,
        chunk_samples: 44100 * 4,
        ..small
    };
    assert!(big.estimated_peak_bytes() > small.estimated_peak_bytes());
}
