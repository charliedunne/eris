//! Device selection with automatic CPU fallback (spec: compute-backends
//! — selector, fallback with explanation, never silent).

use crate::backend::{BackendKind, DeviceInfo};
use crate::matrix::VerifiedMatrix;

/// The user's device preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicePreference {
    /// Automatic: verified GPU when available, otherwise CPU.
    Auto,
    /// Force CPU (ignores GPUs).
    CpuOnly,
    /// Prefer GPU; fall back to CPU with an explanation when unavailable.
    GpuPreferred,
}

/// The result of backend selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The backend to use.
    pub backend: BackendKind,
    /// Explanation when the selection fell back to CPU from a GPU
    /// preference (never silent).
    pub fallback_explanation: Option<String>,
}

/// Selects the backend for a model, honoring the preference and the
/// verified matrix.
///
/// A GPU is only selected when (a) compatible NVIDIA hardware is
/// detected and (b) the model × CUDA combination is verified. A GPU
/// preference that cannot be honored always carries an explanation —
/// the application never presents a GPU option that fails silently.
#[must_use]
pub fn select_backend(
    preference: DevicePreference,
    matrix: &VerifiedMatrix,
    devices: &DeviceInfo,
    model_id: &str,
) -> Selection {
    let gpu_hardware = devices.nvidia_gpu.is_some();
    let gpu_verified = matrix.is_verified(model_id, BackendKind::Cuda);
    let gpu_usable = gpu_hardware && gpu_verified;

    match preference {
        DevicePreference::CpuOnly => Selection {
            backend: BackendKind::Cpu,
            fallback_explanation: None,
        },
        DevicePreference::GpuPreferred | DevicePreference::Auto => {
            if gpu_usable {
                Selection {
                    backend: BackendKind::Cuda,
                    fallback_explanation: None,
                }
            } else if preference == DevicePreference::GpuPreferred {
                let reason = if !gpu_hardware {
                    "No compatible NVIDIA GPU detected.".to_string()
                } else {
                    format!("The GPU backend for model '{model_id}' is not verified for quality.")
                };
                Selection {
                    backend: BackendKind::Cpu,
                    fallback_explanation: Some(format!(
                        "{reason} Falling back to CPU; processing may be slower."
                    )),
                }
            } else {
                // Auto without usable GPU: CPU is the normal path, not a
                // fallback — no explanation noise.
                Selection {
                    backend: BackendKind::Cpu,
                    fallback_explanation: None,
                }
            }
        }
    }
}
