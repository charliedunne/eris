//! Compute backends: device detection and the CPU inference backend.
//!
//! CPU is the always-available baseline (spec: compute-backends). GPU
//! acceleration is optional and only offered when verified (the
//! verification matrix lives in [`crate::matrix`]).

#[cfg(feature = "onnx")]
use std::collections::BTreeMap;
#[cfg(feature = "onnx")]
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use eris_core::error::ErisError;
#[cfg(feature = "onnx")]
use ndarray::Dimension;

/// A compute backend that can execute ONNX models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackendKind {
    /// Central processing unit (always available baseline).
    Cpu,
    /// NVIDIA CUDA (optional package, verified models only).
    Cuda,
    /// Microsoft DirectML (optional package, verified models only).
    DirectMl,
}

/// A detected NVIDIA GPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuInfo {
    /// GPU name as reported by the driver.
    pub name: String,
}

/// Machine device information (safe detection results).
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    /// Logical CPU cores available.
    pub cpu_cores: usize,
    /// Available system memory in bytes.
    pub available_memory_bytes: u64,
    /// Detected compatible NVIDIA GPU, if any.
    pub nvidia_gpu: Option<GpuInfo>,
}

/// Detects the machine's devices safely (no side effects beyond probing).
///
/// CPU and memory are always reported; the NVIDIA GPU is reported only
/// when a working driver probe succeeds.
#[must_use]
pub fn detect_devices() -> DeviceInfo {
    DeviceInfo {
        cpu_cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        available_memory_bytes: detect_available_memory(),
        nvidia_gpu: detect_nvidia_gpu(),
    }
}

/// Reads the available system memory in bytes.
fn detect_available_memory() -> u64 {
    let mut sys = sysinfo::System::new_all();
    sys.refresh_memory();
    // sysinfo 0.30 reports memory in KiB.
    sys.available_memory().saturating_mul(1024)
}

/// Probes for a compatible NVIDIA GPU via `nvidia-smi`.
///
/// Returns `None` when no driver/tool is present (safe: never panics).
fn detect_nvidia_gpu() -> Option<GpuInfo> {
    let output = Command::new("nvidia-smi")
        .args(["--query-gpu=name", "--format=csv,noheader"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        None
    } else {
        Some(GpuInfo { name })
    }
}

/// A compute backend capable of running ONNX sessions.
pub trait InferenceBackend: Send + Sync {
    /// The kind of this backend.
    fn kind(&self) -> BackendKind;

    /// Whether this backend is currently usable.
    fn is_available(&self) -> bool;
}

/// One output tensor of an inference run.
#[derive(Debug, Clone)]
pub struct OutputTensor {
    /// Output tensor name.
    pub name: String,
    /// Tensor shape (dimensions).
    pub shape: Vec<usize>,
    /// Tensor data (float32).
    pub data: Vec<f32>,
}

/// The CPU inference backend (ONNX Runtime, CPU execution provider).
///
/// Always available; the baseline on which every other capability
/// depends (spec: "the CPU edition must be fully functional").
///
/// Requires the `onnx` feature (default). Note: ort's prebuilt binaries
/// require an x86_64 CPU with AVX2.
#[cfg(feature = "onnx")]
pub struct CpuBackend {
    env: ort::environment::Environment,
}

#[cfg(feature = "onnx")]
impl CpuBackend {
    /// Creates the CPU backend (initializes ONNX Runtime, telemetry off).
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when ONNX Runtime
    /// cannot be initialized.
    pub fn new() -> Result<Self, ErisError> {
        let env = ort::environment::init()
            .with_name(eris_core::app_name())
            .with_telemetry(false)
            .build()
            .map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("ONNX Runtime initialization failed: {e}"),
            })?;
        Ok(Self { env })
    }

    /// Loads an ONNX model file into a session.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when the model cannot
    /// be loaded (missing file, corrupt graph, unsupported opset).
    pub fn load_session(&self, path: &Path) -> Result<ort::session::Session, ErisError> {
        ort::session::Session::builder(&self.env)
            .map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("session builder failed: {e}"),
            })?
            .commit_from_file(path)
            .map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("model '{}' could not be loaded: {e}", path.display()),
            })
    }

    /// Runs one input tensor through the session and returns all output
    /// tensors.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when the run fails or
    /// an output cannot be extracted.
    pub fn run_input_tensor(
        &self,
        session: &mut ort::session::Session,
        input_name: &str,
        shape: &[usize],
        data: &[f32],
    ) -> Result<BTreeMap<String, OutputTensor>, ErisError> {
        let tensor =
            ort::value::Tensor::from_array((shape.to_vec(), data.to_vec())).map_err(|e| {
                ErisError::IncompatibleFormat {
                    detail: format!("input tensor could not be built: {e}"),
                }
            })?;

        let outputs = session
            .run(ort::inputs![input_name => tensor])
            .map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("inference run failed: {e}"),
            })?;

        let mut result = BTreeMap::new();
        for (name, value) in outputs.iter() {
            let (shape_ref, slice) =
                value
                    .try_extract_tensor::<f32>()
                    .map_err(|e| ErisError::IncompatibleFormat {
                        detail: format!("output '{name}' could not be extracted: {e}"),
                    })?;
            result.insert(
                name.to_string(),
                OutputTensor {
                    name: name.to_string(),
                    shape: shape_ref.to_ixdyn().slice().to_vec(),
                    data: slice.to_vec(),
                },
            );
        }
        Ok(result)
    }
}

#[cfg(feature = "onnx")]
impl Default for CpuBackend {
    fn default() -> Self {
        Self::new().expect("CPU backend must initialize on a conforming machine")
    }
}

#[cfg(feature = "onnx")]
impl InferenceBackend for CpuBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Cpu
    }

    fn is_available(&self) -> bool {
        true
    }
}
