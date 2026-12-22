//! Run reports: what a separation run produced, with honest labeling
//! of stages, limitations, and reconstruction fidelity.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;

/// The report of one separation run (stored inside the workspace).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    /// Unique run identifier.
    pub run_id: String,
    /// Start time (Unix seconds).
    pub started_unix: u64,
    /// Finish time (Unix seconds).
    pub finished_unix: u64,
    /// Input mix length in frames.
    pub mix_frames: usize,
    /// Input mix sample rate.
    pub mix_sample_rate: u32,
    /// Input mix channel count.
    pub mix_channels: u16,
    /// Categories the user selected.
    pub selection: Vec<StemCategory>,
    /// Stages that ran (honest labeling of what produced the results).
    pub stages_used: Vec<String>,
    /// Stems produced for the selection.
    pub produced_stems: Vec<String>,
    /// Categories that could not be produced, with explanations.
    pub unavailable_categories: Vec<(StemCategory, String)>,
    /// Limitations recorded for this run.
    pub limitations: Vec<String>,
    /// Relative L2 reconstruction error (stems + Other vs mix).
    pub fidelity_error: f64,
    /// Whether the run was cancelled.
    pub cancelled: bool,
    /// Human-readable description of the backend/stages used.
    pub backend_description: String,
}

impl RunReport {
    /// Generates a fresh run id.
    #[must_use]
    pub fn new_run_id() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("run-{nanos}-{}", std::process::id())
    }

    /// Saves the report inside the workspace
    /// (`<workspace>/.eris/reports/<run_id>.json`).
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the file cannot be
    /// written inside the workspace.
    pub fn save(&self, ws: &Workspace) -> Result<PathBuf, ErisError> {
        let contents =
            serde_json::to_string_pretty(self).map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("report could not be serialized: {e}"),
            })?;
        let rel = PathBuf::from(".eris/reports").join(format!("{}.json", self.run_id));
        ws.write_file(&rel, contents.as_bytes())
    }
}
