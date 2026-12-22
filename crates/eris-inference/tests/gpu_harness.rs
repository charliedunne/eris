//! CPU-vs-GPU consistency harness (spec: compute-backends; task 12.2).
//!
//! Verifies the gating contract: outputs are within tolerance where a
//! verified GPU backend exists; OTHERWISE the GPU option is not
//! offered (never silent, never faked). On machines without a verified
//! GPU (this baseline), the "otherwise" branch is the one under test.

use eris_inference::backend::{BackendKind, DeviceInfo, GpuInfo};
use eris_inference::matrix::{MatrixEntry, VerifiedMatrix};
use eris_inference::selector::{DevicePreference, select_backend};

/// A device set without any NVIDIA GPU.
fn devices_without_gpu() -> DeviceInfo {
    DeviceInfo {
        cpu_cores: 4,
        available_memory_bytes: 8 * 1024 * 1024 * 1024,
        nvidia_gpu: None,
    }
}

/// A device set with an NVIDIA GPU present.
fn devices_with_gpu() -> DeviceInfo {
    DeviceInfo {
        nvidia_gpu: Some(GpuInfo {
            name: "Test GPU".to_string(),
        }),
        ..devices_without_gpu()
    }
}

/// An empty verification matrix (nothing GPU-verified).
fn empty_matrix() -> VerifiedMatrix {
    VerifiedMatrix::default()
}

/// A matrix with one verified model × CUDA combination.
fn verified_matrix(model: &str) -> VerifiedMatrix {
    let mut matrix = VerifiedMatrix::default();
    matrix.record(MatrixEntry {
        model_id: model.to_string(),
        backend: BackendKind::Cuda,
        verified: true,
        note: "harness fixture".to_string(),
    });
    matrix
}

/// Scenario: no GPU hardware — the GPU option is NOT offered; a GPU
/// preference falls back to CPU with an explanation (never silent).
#[test]
fn gpu_option_not_offered_without_hardware() {
    let devices = devices_without_gpu();
    let matrix = empty_matrix();

    let sel = select_backend(DevicePreference::GpuPreferred, &matrix, &devices, "m1");
    assert_eq!(sel.backend, BackendKind::Cpu, "GPU must not be offered");
    assert!(
        sel.fallback_explanation.is_some(),
        "fallback must carry an explanation (never silent)"
    );

    let sel = select_backend(DevicePreference::Auto, &matrix, &devices, "m1");
    assert_eq!(sel.backend, BackendKind::Cpu);
}

/// Scenario: GPU hardware present but NOT verified — the GPU option is
/// still not offered; the explanation says why.
#[test]
fn gpu_option_not_offered_without_verification() {
    let devices = devices_with_gpu();
    let matrix = empty_matrix();

    let sel = select_backend(DevicePreference::GpuPreferred, &matrix, &devices, "m1");
    assert_eq!(
        sel.backend,
        BackendKind::Cpu,
        "unverified GPU must not be offered"
    );
    let explanation = sel.fallback_explanation.expect("explanation required");
    assert!(
        explanation.to_lowercase().contains("not verified")
            || explanation.to_lowercase().contains("quality"),
        "explanation must mention verification: {explanation}"
    );
}

/// Scenario: GPU hardware AND verified combination — the GPU is
/// offered (Auto and GpuPreferred), with no fallback explanation.
#[test]
fn gpu_offered_when_hardware_and_matrix_verified() {
    let devices = devices_with_gpu();
    let matrix = verified_matrix("m1");

    for preference in [DevicePreference::Auto, DevicePreference::GpuPreferred] {
        let sel = select_backend(preference, &matrix, &devices, "m1");
        assert_eq!(
            sel.backend,
            BackendKind::Cuda,
            "verified GPU must be offered for {preference:?}"
        );
        assert!(sel.fallback_explanation.is_none());
    }

    // A different model (not in the matrix) is NOT offered the GPU.
    let sel = select_backend(DevicePreference::GpuPreferred, &matrix, &devices, "other");
    assert_eq!(sel.backend, BackendKind::Cpu);
    assert!(sel.fallback_explanation.is_some());
}

/// Scenario: CpuOnly never offers a GPU, even when verified.
#[test]
fn cpu_only_ignores_gpu() {
    let devices = devices_with_gpu();
    let matrix = verified_matrix("m1");
    let sel = select_backend(DevicePreference::CpuOnly, &matrix, &devices, "m1");
    assert_eq!(sel.backend, BackendKind::Cpu);
    assert!(sel.fallback_explanation.is_none());
}

/// Consistency baseline: backend selection is deterministic (the same
/// inputs always yield the same selection — the property a CPU-vs-GPU
/// numerical comparison harness builds on).
#[test]
fn selection_is_deterministic() {
    let devices = devices_with_gpu();
    let matrix = verified_matrix("m1");
    for _ in 0..3 {
        let a = select_backend(DevicePreference::Auto, &matrix, &devices, "m1");
        let b = select_backend(DevicePreference::Auto, &matrix, &devices, "m1");
        assert_eq!(a, b, "selection must be deterministic");
    }
}
