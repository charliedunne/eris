//! Job state persistence: progress and status of separation runs,
//! stored inside the workspace for recovery and inspection.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;

/// Lifecycle status of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    /// Running.
    Running,
    /// Completed successfully.
    Completed,
    /// Cancelled by the user.
    Cancelled,
    /// Failed.
    Failed,
    /// Interrupted by a crash or process kill (set by startup
    /// recovery; the job can be retried cleanly).
    Interrupted,
}

/// Persisted state of one separation job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobState {
    /// Unique run identifier.
    pub run_id: String,
    /// Current status.
    pub status: JobStatus,
    /// Start time (Unix seconds).
    pub started_unix: u64,
    /// Finish time (Unix seconds), if finished.
    pub finished_unix: Option<u64>,
    /// Stages completed so far.
    pub stages_done: usize,
    /// Total stages planned.
    pub total_stages: usize,
    /// Categories the user selected.
    pub selection: Vec<StemCategory>,
}

/// Current Unix time in seconds.
fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl JobState {
    /// Creates a fresh Running state.
    #[must_use]
    pub fn new(run_id: &str, selection: &[StemCategory], total_stages: usize) -> Self {
        Self {
            run_id: run_id.to_string(),
            status: JobStatus::Running,
            started_unix: now_unix(),
            finished_unix: None,
            stages_done: 0,
            total_stages,
            selection: selection.to_vec(),
        }
    }

    /// Path of the job state file (workspace-relative).
    #[must_use]
    pub fn rel_path(run_id: &str) -> PathBuf {
        PathBuf::from(".eris/state/jobs").join(format!("{run_id}.json"))
    }

    /// Saves the state inside the workspace.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the file cannot be
    /// written inside the workspace.
    pub fn save(&self, ws: &Workspace) -> Result<PathBuf, ErisError> {
        let contents =
            serde_json::to_string_pretty(self).map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("job state could not be serialized: {e}"),
            })?;
        ws.write_file(&Self::rel_path(&self.run_id), contents.as_bytes())
    }

    /// Loads a job state from the workspace.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when the state is
    /// missing or corrupt.
    pub fn load(ws: &Workspace, run_id: &str) -> Result<Self, ErisError> {
        let path = ws.root().join(Self::rel_path(run_id));
        let contents = fs::read_to_string(&path).map_err(|_| ErisError::IncompatibleFormat {
            detail: format!("job state '{run_id}' not found"),
        })?;
        serde_json::from_str(&contents).map_err(|e| ErisError::IncompatibleFormat {
            detail: format!("job state invalid: {e}"),
        })
    }
}
