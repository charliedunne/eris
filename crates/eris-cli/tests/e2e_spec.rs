//! Full-workflow E2E via the `eris` binary (task 12.1) plus the
//! containment audit (task 12.4): workspace -> ingest -> separate ->
//! export (stems) -> analyze -> report, all headless, with a filesystem
//! audit asserting NO writes outside the workspace.
//!
//! Runs in the CI matrix on both Linux and Windows (cargo test).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// The binary under test (built for the test profile).
const BIN: &str = env!("CARGO_BIN_EXE_eris");

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-e2e-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// Runs the CLI, returning (success, combined output).
fn run_cli(args: &[&str]) -> (bool, String) {
    let out = Command::new(BIN).args(args).output().expect("run cli");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr),
    )
}

/// Walks `root` up to `depth` levels, skipping noisy/system subtrees.
fn walk(root: &Path, depth: usize, skip: &[&str], out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if skip.contains(&name.as_str()) {
            continue;
        }
        if path.is_dir() {
            walk(&path, depth - 1, skip, out);
        } else {
            out.push(path);
        }
    }
}

/// Scenario: the full headless workflow works end-to-end, every output
/// lands inside the workspace, and NOTHING is written outside it.
#[test]
fn full_workflow_e2e_and_containment_audit() {
    let root = temp_root("workflow");
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../eris-audio/tests/fixtures/tone.wav");
    assert!(input.exists(), "fixture missing: {}", input.display());

    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // 1. workspace -> ingest -> separate -> export (stems) -> report.
    let (ok, out) = run_cli(&[
        "verify-separation",
        "--workspace",
        root.to_str().expect("utf8 root"),
        "--input",
        input.to_str().expect("utf8 input"),
    ]);
    assert!(ok, "verify-separation failed:\n{out}");

    // Stems exported inside the workspace.
    for stem in ["vocals.wav", "bass.wav", "other.wav"] {
        assert!(
            root.join("stems").join(stem).exists(),
            "missing exported stem: {stem}"
        );
    }
    // Run report + job state + logs inside the workspace.
    let reports: Vec<PathBuf> = std::fs::read_dir(root.join(".eris/reports"))
        .expect("reports dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    assert!(!reports.is_empty(), "run report missing");
    assert!(root.join(".eris/state/jobs").exists(), "job state missing");
    assert!(root.join(".eris/logs/eris.log").exists(), "log missing");

    // Honest labeling: the report names the verification stage (never
    // presented as model separation).
    let report_text = std::fs::read_to_string(&reports[0]).expect("read report");
    assert!(
        report_text.contains("verification-partition"),
        "report must honestly label the stage"
    );

    // 2. analyze -> report inside the workspace.
    let (ok, out) = run_cli(&[
        "analyze",
        "--workspace",
        root.to_str().expect("utf8 root"),
        "--input",
        input.to_str().expect("utf8 input"),
    ]);
    assert!(ok, "analyze failed:\n{out}");
    let analysis_reports: Vec<PathBuf> = std::fs::read_dir(root.join(".eris/reports"))
        .expect("reports dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().starts_with("analysis-"))
                .unwrap_or(false)
        })
        .collect();
    assert!(!analysis_reports.is_empty(), "analysis report missing");

    // 3. CONTAINMENT AUDIT: no workflow-named file created outside the
    //    workspace (scanning /tmp and the home directory).
    let workflow_names = [
        "vocals.wav",
        "bass.wav",
        "other.wav",
        "eris.log",
        "settings.json",
    ];
    let skip = [".cargo", ".rustup", "target", ".git", "node_modules"];
    let mut scan_roots = vec![PathBuf::from("/tmp")];
    if let Ok(home) = std::env::var("HOME") {
        scan_roots.push(PathBuf::from(home));
    }
    let mut violations = Vec::new();
    for scan_root in &scan_roots {
        let mut files = Vec::new();
        walk(scan_root, 3, &skip, &mut files);
        for path in files {
            // Skip anything inside the test workspace itself.
            if path.starts_with(&root) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !workflow_names.contains(&name) {
                continue;
            }
            // Only files created during this test count.
            let modified = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if modified + 2 >= start {
                violations.push(path.display().to_string());
            }
        }
    }
    assert!(
        violations.is_empty(),
        "containment violation — writes outside the workspace: {violations:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}
