//! Verification tests for the CPU inference backend (task 4.2: "a CPU
//! session loads a test model and runs inference").
//!
//! Uses the Basic Pitch model fixture (Apache-2.0, ~226 KB) shipped in
//! `tests/fixtures/nmp.onnx`.
//!
//! Requires the `onnx` feature and an x86_64 CPU with AVX2 (ort's
//! prebuilt binaries requirement); runs in CI, skipped elsewhere.

#![cfg(feature = "onnx")]

use eris_inference::backend::{BackendKind, CpuBackend, InferenceBackend};

/// Path of the Basic Pitch ONNX fixture.
fn fixture_path() -> std::path::PathBuf {
    let mut path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    path.push("tests/fixtures/nmp.onnx");
    path
}

/// The CPU backend is always available and reports its kind.
#[test]
fn cpu_backend_is_available() {
    let backend = CpuBackend::new().expect("CPU backend must initialize");
    assert_eq!(backend.kind(), BackendKind::Cpu);
    assert!(backend.is_available());
}

/// Scenario: a CPU session runs inference on a small test model —
/// Basic Pitch with a zero input of its declared shape produces the
/// declared outputs with finite values.
#[test]
fn cpu_session_runs_basic_pitch() {
    let backend = CpuBackend::new().expect("CPU backend");
    let path = fixture_path();
    assert!(path.exists(), "fixture missing: {}", path.display());

    let mut session = backend
        .load_session(&path)
        .expect("session must load the Basic Pitch model");

    // Input spec (verified from the model graph): float32 [N, 43844, 1].
    let n_samples = 43844usize;
    let input = vec![0.0f32; n_samples];
    let outputs = backend
        .run_input_tensor(
            &mut session,
            "serving_default_input_2:0",
            &[1, n_samples, 1],
            &input,
        )
        .expect("inference must run");

    // Declared outputs: [N, 172, 88], [N, 172, 88], [N, 172, 264].
    let expected: [(&str, usize); 3] = [
        ("StatefulPartitionedCall:2", 88),
        ("StatefulPartitionedCall:1", 88),
        ("StatefulPartitionedCall:0", 264),
    ];
    assert!(outputs.len() >= expected.len(), "expected 3 outputs");

    for (name, last_dim) in expected {
        let tensor = outputs
            .get(name)
            .unwrap_or_else(|| panic!("output '{name}' missing"));
        assert_eq!(tensor.shape.len(), 3, "output '{name}' must be 3-D");
        assert_eq!(tensor.shape[0], 1, "batch dimension");
        assert_eq!(tensor.shape[1], 172, "time dimension");
        assert_eq!(tensor.shape[2], last_dim, "feature dimension");
        assert!(
            tensor.data.iter().all(|v| v.is_finite()),
            "output '{name}' contains non-finite values"
        );
    }
}

/// Loading a nonexistent model file fails with a typed error (not a
/// panic, not silent).
#[test]
fn missing_model_file_fails_cleanly() {
    let backend = CpuBackend::new().expect("CPU backend");
    let result = backend.load_session(std::path::Path::new("/nonexistent/model.onnx"));
    assert!(result.is_err());
}
