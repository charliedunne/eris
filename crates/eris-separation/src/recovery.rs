//! Startup recovery: stale-state cleanup and clean job retry
//! (spec: `specs/observability/spec.md` — recovery without system
//! restart).
//!
//! When the application is killed mid-run, job states are left in
//! `Running`. On restart, recovery marks them `Interrupted` so the
//! workspace stays consistent and the job can be retried. OS-level
//! locks (file locks) are released by the kernel when the process
//! dies, so no resources leak; threads die with the process (no
//! zombies survive a kill).

use std::fs;
use std::path::Path;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::job::{JobState, JobStatus};

/// The jobs directory (relative to the workspace).
const JOBS_DIR: &str = ".eris/state/jobs";

/// Lists all parseable job states, sorted by start time
/// (inspection of interrupted runs; corrupt files are skipped).
///
/// # Errors
///
/// Returns [`ErisError::PermissionDenied`] when the jobs directory
/// cannot be read (a missing directory simply yields no jobs).
pub fn list_jobs(ws: &Workspace) -> Result<Vec<JobState>, ErisError> {
    let dir = ws.resolve_inside(Path::new(JOBS_DIR))?;
    let mut jobs = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(jobs),
        Err(_) => {
            return Err(ErisError::PermissionDenied {
                path: dir.display().to_string(),
            });
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(contents) = fs::read_to_string(&path)
            && let Ok(job) = serde_json::from_str::<JobState>(&contents)
        {
            jobs.push(job);
        }
    }
    jobs.sort_by_key(|j| j.started_unix);
    Ok(jobs)
}

/// Recovers stale state after a crash or process kill:
///
/// - Jobs left in `Running` are marked `Interrupted` (with a finish
///   time) so the workspace stays consistent and retry is clean.
/// - Corrupt job files are skipped (they cannot be trusted).
///
/// Returns the run ids that were recovered.
///
/// # Errors
///
/// Returns [`ErisError::PermissionDenied`] when the jobs directory
/// cannot be read or a recovered state cannot be written.
pub fn recover_stale_jobs(ws: &Workspace) -> Result<Vec<String>, ErisError> {
    let mut recovered = Vec::new();
    for mut job in list_jobs(ws)? {
        if job.status != JobStatus::Running {
            continue;
        }
        job.status = JobStatus::Interrupted;
        job.finished_unix = Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        );
        job.save(ws)?;
        recovered.push(job.run_id);
    }
    Ok(recovered)
}
