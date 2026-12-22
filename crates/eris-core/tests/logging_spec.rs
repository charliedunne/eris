//! Verification tests for the `observability` capability: rotating
//! logs inside the workspace and privacy scrubbing
//! (derived from `specs/observability/spec.md` scenarios).

use eris_core::logging::{LogPolicy, RotatingLogger, scrub};
use eris_core::workspace::Workspace;

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-log-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// Scenario: log rotation — size/count-based, all inside the workspace.
#[test]
fn log_rotation_by_size_and_count() {
    let root = temp_root("rotation");
    let ws = Workspace::open(&root).expect("workspace");
    // Small threshold so rotation triggers quickly; keep 2 rotated files.
    let policy = LogPolicy {
        max_bytes: 300,
        max_rotated: 2,
    };
    let mut logger = RotatingLogger::with_policy(&ws, policy);

    for i in 0..60 {
        logger
            .log(
                "info",
                "test",
                &format!("entry number {i} with some padding text"),
            )
            .expect("log write");
    }

    let logs = ws.logs_dir();
    assert!(logs.exists(), "logs dir must exist inside the workspace");
    let files: Vec<String> = std::fs::read_dir(&logs)
        .expect("read logs")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();

    // Current file + at most max_rotated rotated files.
    assert!(
        files.iter().any(|f| f == "eris.log"),
        "current log must exist"
    );
    assert!(
        files.len() <= policy.max_rotated as usize + 1,
        "log count must stay bounded: {files:?}"
    );
    // Every file inside the workspace (containment).
    for f in &files {
        assert!(
            logs.join(f).starts_with(&root),
            "log file outside workspace: {f}"
        );
    }
    // The current file respects the threshold (last write may cross it
    // only by one line).
    let current_size = std::fs::metadata(logs.join("eris.log"))
        .expect("meta")
        .len();
    assert!(
        current_size <= policy.max_bytes + 200,
        "current log unbounded: {current_size}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: entries are timestamped, leveled, and carry the error class.
#[test]
fn log_entries_carry_timestamp_level_and_class() {
    let root = temp_root("entries");
    let ws = Workspace::open(&root).expect("workspace");
    let mut logger = RotatingLogger::open(&ws);
    logger
        .log("error", "file_locked", "the file is locked")
        .expect("log");
    let contents = std::fs::read_to_string(ws.logs_dir().join("eris.log")).expect("read");
    assert!(contents.contains("[error]"), "level missing: {contents}");
    assert!(
        contents.contains("file_locked"),
        "class missing: {contents}"
    );
    assert!(contents.contains("the file is locked"), "message missing");
    // Timestamp: a Unix-seconds number at the start.
    let first: String = contents
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    assert!(
        first.len() >= 9,
        "entry must start with a Unix timestamp: {contents}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: sensitive data scrubbing — no full private paths.
#[test]
fn scrub_masks_private_paths() {
    let scrubbed = scrub("opened /home/alice/private/songs/demo.wav for analysis");
    assert!(
        !scrubbed.contains("/home/alice"),
        "private path leaked: {scrubbed}"
    );
    assert!(
        !scrubbed.contains("demo.wav") || !scrubbed.contains('/'),
        "full path must not survive: {scrubbed}"
    );

    // Windows-style absolute paths are masked too.
    let win = scrub(r"file C:\Users\alice\secret.wav locked");
    assert!(!win.contains("alice"), "windows path leaked: {win}");

    // Workspace-relative paths are not private and survive.
    let rel = scrub("wrote input/song.wav to stems/vocals.wav");
    assert!(
        rel.contains("input/song.wav"),
        "relative path must survive: {rel}"
    );
}

/// Scenario: credentials are redacted (never logged).
#[test]
fn scrub_redacts_credentials() {
    let scrubbed = scrub("login password=hunter2 token=abc123xyz api_key=sk-123");
    assert!(!scrubbed.contains("hunter2"), "password leaked: {scrubbed}");
    assert!(!scrubbed.contains("abc123xyz"), "token leaked: {scrubbed}");
    assert!(!scrubbed.contains("sk-123"), "api key leaked: {scrubbed}");

    let url = scrub("fetching https://user:secret@example.com/audio");
    assert!(!url.contains("secret"), "url credentials leaked: {url}");

    let bearer = scrub("Authorization: Bearer eyJhbGciOi header");
    assert!(
        !bearer.contains("eyJhbGciOi"),
        "bearer token leaked: {bearer}"
    );
}

/// Audio content can never be logged: the logger API accepts only text
/// messages (no sample buffers), so songs cannot enter the log by
/// construction (spec: log privacy). This test documents the API shape.
#[test]
fn logger_accepts_only_text_messages() {
    let root = temp_root("api");
    let ws = Workspace::open(&root).expect("workspace");
    let mut logger = RotatingLogger::open(&ws);
    // The signature takes &str only — there is no API to pass samples.
    logger
        .log("info", "run", "separation started")
        .expect("log");
    let contents = std::fs::read_to_string(ws.logs_dir().join("eris.log")).expect("read");
    assert!(contents.contains("separation started"));
    let _ = std::fs::remove_dir_all(&root);
}
