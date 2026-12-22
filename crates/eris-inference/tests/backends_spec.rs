//! Verification tests for the `compute-backends` capability
//! (derived from `specs/compute-backends/spec.md` scenarios).

use eris_core::workspace::Workspace;
use eris_inference::backend::{BackendKind, DeviceInfo, GpuInfo, detect_devices};
use eris_inference::matrix::{MatrixEntry, VerifiedMatrix};
use eris_inference::selector::{DevicePreference, Selection, select_backend};

/// Scenario: CPU baseline — the machine always reports at least one CPU
/// and usable memory information.
#[test]
fn cpu_always_detected() {
    let devices = detect_devices();
    assert!(devices.cpu_cores >= 1);
    assert!(devices.available_memory_bytes > 0);
}

/// Scenario: GPU present but unverified — the GPU option is not selected;
/// fallback to CPU carries a clear explanation (never silent).
#[test]
fn unverified_gpu_falls_back_to_cpu_with_explanation() {
    let devices = DeviceInfo {
        cpu_cores: 4,
        available_memory_bytes: 8 * 1024 * 1024 * 1024,
        nvidia_gpu: Some(GpuInfo {
            name: "Test NVIDIA GPU".to_string(),
        }),
    };
    let matrix = VerifiedMatrix::default(); // nothing verified
    let selection = select_backend(DevicePreference::GpuPreferred, &matrix, &devices, "scnet");

    assert_eq!(selection.backend, BackendKind::Cpu);
    let explanation = selection
        .fallback_explanation
        .expect("fallback must carry an explanation");
    assert!(explanation.to_lowercase().contains("gpu"));
}

/// Scenario: Automatic selection with a verified GPU — the GPU backend
/// is used.
#[test]
fn verified_gpu_is_selected() {
    let devices = DeviceInfo {
        cpu_cores: 4,
        available_memory_bytes: 8 * 1024 * 1024 * 1024,
        nvidia_gpu: Some(GpuInfo {
            name: "Test NVIDIA GPU".to_string(),
        }),
    };
    let mut matrix = VerifiedMatrix::default();
    matrix.record(MatrixEntry {
        model_id: "scnet".to_string(),
        backend: BackendKind::Cuda,
        verified: true,
        note: "int8 parity verified".to_string(),
    });

    for preference in [DevicePreference::Auto, DevicePreference::GpuPreferred] {
        let selection = select_backend(preference, &matrix, &devices, "scnet");
        assert_eq!(selection.backend, BackendKind::Cuda);
        assert!(selection.fallback_explanation.is_none());
    }
}

/// Scenario: no compatible GPU — Automatic selection uses CPU.
#[test]
fn auto_without_gpu_selects_cpu() {
    let devices = DeviceInfo {
        cpu_cores: 2,
        available_memory_bytes: 4 * 1024 * 1024 * 1024,
        nvidia_gpu: None,
    };
    let selection = select_backend(
        DevicePreference::Auto,
        &VerifiedMatrix::default(),
        &devices,
        "scnet",
    );
    assert_eq!(selection.backend, BackendKind::Cpu);
}

/// Manual CPU selection ignores available GPUs.
#[test]
fn cpu_only_preference_ignores_gpu() {
    let devices = DeviceInfo {
        cpu_cores: 4,
        available_memory_bytes: 8 * 1024 * 1024 * 1024,
        nvidia_gpu: Some(GpuInfo {
            name: "Test NVIDIA GPU".to_string(),
        }),
    };
    let mut matrix = VerifiedMatrix::default();
    matrix.record(MatrixEntry {
        model_id: "scnet".to_string(),
        backend: BackendKind::Cuda,
        verified: true,
        note: String::new(),
    });
    let selection = select_backend(DevicePreference::CpuOnly, &matrix, &devices, "scnet");
    assert_eq!(selection.backend, BackendKind::Cpu);
}

/// CPU is always a verified backend (the baseline requirement).
#[test]
fn cpu_is_always_verified() {
    let matrix = VerifiedMatrix::default();
    assert!(matrix.is_verified("any-model", BackendKind::Cpu));
}

/// The workspace-based detection path integrates with the workspace
/// (models directory exists; detection itself is machine-local).
#[test]
fn detection_works_with_workspace() {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-backend-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    let ws = Workspace::open(&dir).expect("workspace");
    assert!(ws.models_dir().is_dir());
    let _ = detect_devices();
    std::fs::remove_dir_all(&dir).ok();
}

/// Selection result type sanity: Auto without GPU carries no bogus
/// fallback explanation (nothing was requested beyond CPU).
#[test]
fn auto_cpu_selection_has_no_fallback_noise() {
    let devices = DeviceInfo {
        cpu_cores: 2,
        available_memory_bytes: 4 * 1024 * 1024 * 1024,
        nvidia_gpu: None,
    };
    let selection: Selection = select_backend(
        DevicePreference::Auto,
        &VerifiedMatrix::default(),
        &devices,
        "m",
    );
    assert_eq!(selection.backend, BackendKind::Cpu);
    assert!(selection.fallback_explanation.is_none());
}
