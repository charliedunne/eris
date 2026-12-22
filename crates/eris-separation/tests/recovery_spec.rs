//! Verification tests for the `observability` capability: startup
//! recovery (stale-state cleanup, clean retry) and job-state
//! inspection (derived from `specs/observability/spec.md` scenarios).

use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;
use eris_separation::job::{JobState, JobStatus};
use eris_separation::recovery::{list_jobs, recover_stale_jobs};

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!(
        "eris-recovery-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// Saves a job state with the given status.
fn save_job(ws: &Workspace, run_id: &str, status: JobStatus) {
    let mut job = JobState::new(run_id, &[StemCategory::Vocals], 2);
    job.status = status;
    job.save(ws).expect("save job");
}

/// Scenario: crash mid-processing — a job left Running by a dead
/// process is released on restart and the workspace stays consistent.
#[test]
fn stale_running_jobs_recovered_on_startup() {
    let root = temp_root("stale");
    let ws = Workspace::open(&root).expect("workspace");
    save_job(&ws, "run-stale", JobStatus::Running);

    let recovered = recover_stale_jobs(&ws).expect("recovery");
    assert_eq!(recovered, vec!["run-stale".to_string()]);

    // The stale job is now marked Interrupted with a finish time.
    let job = JobState::load(&ws, "run-stale").expect("load");
    assert_eq!(job.status, JobStatus::Interrupted);
    assert!(
        job.finished_unix.is_some(),
        "interrupted job needs a finish time"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: terminal jobs are never touched by recovery.
#[test]
fn terminal_jobs_untouched() {
    let root = temp_root("terminal");
    let ws = Workspace::open(&root).expect("workspace");
    save_job(&ws, "run-done", JobStatus::Completed);
    save_job(&ws, "run-cancelled", JobStatus::Cancelled);
    save_job(&ws, "run-failed", JobStatus::Failed);

    let recovered = recover_stale_jobs(&ws).expect("recovery");
    assert!(recovered.is_empty(), "terminal jobs must not be recovered");

    for (id, expected) in [
        ("run-done", JobStatus::Completed),
        ("run-cancelled", JobStatus::Cancelled),
        ("run-failed", JobStatus::Failed),
    ] {
        let job = JobState::load(&ws, id).expect("load");
        assert_eq!(job.status, expected, "{id} status changed");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: the job can be retried cleanly after an interruption
/// (no zombie state, workspace consistent).
#[test]
fn clean_retry_after_interrupted() {
    let root = temp_root("retry");
    let ws = Workspace::open(&root).expect("workspace");
    save_job(&ws, "run-1", JobStatus::Running);
    recover_stale_jobs(&ws).expect("recovery");

    // Retry: a fresh job for the same selection runs to completion.
    let mut retry = JobState::new("run-2", &[StemCategory::Vocals], 2);
    retry.save(&ws).expect("save retry");
    retry.status = JobStatus::Completed;
    retry.finished_unix = Some(1);
    retry.save(&ws).expect("complete retry");

    // Both jobs inspectable; workspace consistent.
    let jobs = list_jobs(&ws).expect("list");
    assert_eq!(jobs.len(), 2);
    let stale = jobs.iter().find(|j| j.run_id == "run-1").expect("stale");
    assert_eq!(stale.status, JobStatus::Interrupted);
    let fresh = jobs.iter().find(|j| j.run_id == "run-2").expect("fresh");
    assert_eq!(fresh.status, JobStatus::Completed);
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: interrupted run inspected — persisted state reports what
/// was in progress (stages done, selection).
#[test]
fn interrupted_run_inspectable() {
    let root = temp_root("inspect");
    let ws = Workspace::open(&root).expect("workspace");
    let mut job = JobState::new(
        "run-partial",
        &[StemCategory::Vocals, StemCategory::Bass],
        3,
    );
    job.stages_done = 1;
    job.status = JobStatus::Running;
    job.save(&ws).expect("save");
    recover_stale_jobs(&ws).expect("recovery");

    let jobs = list_jobs(&ws).expect("list");
    let inspected = jobs
        .iter()
        .find(|j| j.run_id == "run-partial")
        .expect("found");
    assert_eq!(inspected.status, JobStatus::Interrupted);
    assert_eq!(
        inspected.stages_done, 1,
        "progress-at-interruption preserved"
    );
    assert_eq!(inspected.total_stages, 3);
    assert_eq!(
        inspected.selection,
        vec![StemCategory::Vocals, StemCategory::Bass]
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Corrupt job files are skipped without breaking recovery.
#[test]
fn corrupt_job_files_skipped() {
    let root = temp_root("corrupt");
    let ws = Workspace::open(&root).expect("workspace");
    save_job(&ws, "run-ok", JobStatus::Running);
    // A corrupt file in the jobs directory.
    let jobs_dir = ws.eris_dir().join("state/jobs");
    std::fs::write(jobs_dir.join("run-bad.json"), "not json{{{").expect("write corrupt");

    let recovered = recover_stale_jobs(&ws).expect("recovery must not fail");
    assert_eq!(recovered, vec!["run-ok".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}
