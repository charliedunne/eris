//! Typed error taxonomy for eris.
//!
//! Every failure the application can surface maps to one of the ten
//! distinct classes required by the spec (`specs/observability/spec.md`).
//! Each class carries a stable code and a distinct, comprehensible
//! user-facing message.

use std::fmt;

/// The ten distinct failure classes of the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErisError {
    /// The required AI model is not installed/registered.
    ModelAbsent { model: String },
    /// An installed model does not match its recorded SHA-256 hash.
    IncorrectHash { model: String },
    /// The input file or data cannot be processed.
    IncompatibleFormat { detail: String },
    /// Not enough memory for the requested operation.
    InsufficientMemory { detail: String },
    /// The GPU backend is not compatible or not verified.
    GpuIncompatible { detail: String },
    /// Permission denied for a path or operation.
    PermissionDenied { path: String },
    /// A file is locked by another application.
    FileLocked { path: String },
    /// A network path became unavailable.
    NetworkPathDisconnected { url: String },
    /// No usable audio output device is available.
    AudioDeviceUnavailable { device: String },
    /// The user cancelled the operation.
    UserCancelled,
}

impl ErisError {
    /// Returns the stable class code of the error.
    ///
    /// @return A short snake_case identifier unique per class.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            ErisError::ModelAbsent { .. } => "model_absent",
            ErisError::IncorrectHash { .. } => "incorrect_hash",
            ErisError::IncompatibleFormat { .. } => "incompatible_format",
            ErisError::InsufficientMemory { .. } => "insufficient_memory",
            ErisError::GpuIncompatible { .. } => "gpu_incompatible",
            ErisError::PermissionDenied { .. } => "permission_denied",
            ErisError::FileLocked { .. } => "file_locked",
            ErisError::NetworkPathDisconnected { .. } => "network_path_disconnected",
            ErisError::AudioDeviceUnavailable { .. } => "audio_device_unavailable",
            ErisError::UserCancelled => "user_cancelled",
        }
    }

    /// Returns the distinct user-facing message for this error class.
    ///
    /// Messages never include full private paths, credentials, or audio
    /// content (privacy rule).
    #[must_use]
    pub fn user_message(&self) -> String {
        match self {
            ErisError::ModelAbsent { model } => format!(
                "The AI model '{model}' is not installed. Install it explicitly from the model manager to continue."
            ),
            ErisError::IncorrectHash { model } => format!(
                "The model '{model}' failed its SHA-256 verification (file altered or corrupted). It will not be used."
            ),
            ErisError::IncompatibleFormat { detail } => {
                format!(
                    "Incompatible format: {detail}. The file cannot be processed in this format."
                )
            }
            ErisError::InsufficientMemory { detail } => {
                format!(
                    "Insufficient memory: {detail}. Try a shorter track or enable segmented processing."
                )
            }
            ErisError::GpuIncompatible { detail } => {
                format!("GPU not compatible: {detail}. Falling back to CPU is available.")
            }
            ErisError::PermissionDenied { path } => {
                format!("Permission denied for '{path}'. Check folder permissions and try again.")
            }
            ErisError::FileLocked { path } => {
                format!(
                    "The file '{path}' is locked by another application. Close it and try again."
                )
            }
            ErisError::NetworkPathDisconnected { url } => {
                format!(
                    "Network path disconnected while reaching '{url}'. Check the connection and retry."
                )
            }
            ErisError::AudioDeviceUnavailable { device } => {
                format!(
                    "Audio device '{device}' is not available. Connect an output device or choose another one."
                )
            }
            ErisError::UserCancelled => "Operation cancelled by the user.".to_string(),
        }
    }
}

impl fmt::Display for ErisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.class(), self.user_message())
    }
}

impl std::error::Error for ErisError {}

#[cfg(test)]
mod tests {
    use super::ErisError;

    /// Every class must produce a distinct user message (spec scenario:
    /// each class reported distinctly).
    #[test]
    fn messages_are_distinct_per_class() {
        let samples = [
            ErisError::ModelAbsent { model: "m1".into() },
            ErisError::IncorrectHash { model: "m2".into() },
            ErisError::IncompatibleFormat {
                detail: "d1".into(),
            },
            ErisError::InsufficientMemory {
                detail: "d2".into(),
            },
            ErisError::GpuIncompatible {
                detail: "d3".into(),
            },
            ErisError::PermissionDenied { path: "p1".into() },
            ErisError::FileLocked { path: "p2".into() },
            ErisError::NetworkPathDisconnected { url: "u1".into() },
            ErisError::AudioDeviceUnavailable {
                device: "d4".into(),
            },
            ErisError::UserCancelled,
        ];
        let mut messages: Vec<String> = samples.iter().map(|e| e.user_message()).collect();
        messages.sort();
        let count = messages.len();
        messages.dedup();
        assert_eq!(messages.len(), count, "user messages must be distinct");
    }
}
