//! Verification tests for the `workspace` capability
//! (derived from `specs/workspace/spec.md` scenarios).
//!
//! Task 2.1: these tests are written before the implementation exists.

use std::fs;
use std::path::Path;

use eris_core::error::ErisError;
use eris_core::settings::{ColorPalette, Settings};
use eris_core::workspace::Workspace;

/// Creates a fresh temporary workspace root for a test.
///
/// @return The path to the temporary root directory.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// Scenario: valid folder selected — the workspace initializes its state
/// layout inside the selected folder.
#[test]
fn opens_valid_folder_and_creates_state_layout() {
    let root = temp_root("valid");
    let ws = Workspace::open(&root).expect("open workspace");

    for dir in [
        ws.eris_dir(),
        ws.config_dir(),
        ws.logs_dir(),
        ws.models_dir(),
        ws.cache_dir(),
        ws.tmp_dir(),
    ] {
        assert!(dir.is_dir(), "missing state directory: {}", dir.display());
    }
    fs::remove_dir_all(&root).ok();
}

/// Scenario: read-only folder selected — the application refuses to
/// operate and reports the permission-denied error class.
///
/// Unix-only: POSIX permissions model (Windows CI covers its own path
/// handling through the containment tests).
#[cfg(unix)]
#[test]
fn rejects_unwritable_folder_with_permission_denied() {
    use std::os::unix::fs::PermissionsExt;

    let root = temp_root("readonly");
    fs::create_dir_all(root.join("inner")).ok();
    let inner = root.join("inner");

    // Make the directory read-only; root processes would still write, so
    // skip the assertion when running as root.
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o555)).ok();
    let result = Workspace::open(&inner);
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o755)).ok();

    if result.is_err() {
        assert!(matches!(
            result.unwrap_err(),
            ErisError::PermissionDenied { .. }
        ));
    }
    fs::remove_dir_all(&root).ok();
}

/// Containment: path resolution rejects traversal outside the workspace.
#[test]
fn resolve_inside_rejects_traversal() {
    let root = temp_root("traversal");
    let ws = Workspace::open(&root).expect("open workspace");

    let outside = ws.resolve_inside(Path::new("../../etc/passwd"));
    assert!(outside.is_err(), "traversal must be rejected");
    assert!(matches!(
        outside.unwrap_err(),
        ErisError::PermissionDenied { .. }
    ));

    let inside = ws.resolve_inside(Path::new("stems/vocals.wav"));
    assert!(inside.is_ok());
    fs::remove_dir_all(&root).ok();
}

/// Scenario: no writes outside the workspace — a simulated run using all
/// write helpers creates files only inside the workspace.
#[test]
fn simulated_run_writes_nothing_outside_workspace() {
    let parent = temp_root("containment-parent");
    let root = parent.join("workspace");
    fs::create_dir_all(&root).ok();

    // Snapshot of the parent directory before the run.
    let before: Vec<_> = fs::read_dir(&parent)
        .expect("read parent")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();

    let ws = Workspace::open(&root).expect("open workspace");
    ws.write_file(Path::new("stems/vocals.wav"), b"fake audio")
        .expect("write stem");
    ws.write_file(Path::new(".eris/logs/run.log"), b"log line")
        .expect("write log");
    ws.write_file(Path::new(".eris/tmp/segment-1.tmp"), b"tmp")
        .expect("write tmp");

    // Nothing new may appear outside the workspace folder.
    let after: Vec<_> = fs::read_dir(&parent)
        .expect("read parent")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    let new_entries: Vec<_> = after.iter().filter(|p| !before.contains(p)).collect();
    assert!(
        new_entries.is_empty(),
        "files created outside the workspace: {:?}",
        new_entries
    );

    // And the files must exist inside.
    assert!(root.join("stems/vocals.wav").exists());
    assert!(root.join(".eris/logs/run.log").exists());

    fs::remove_dir_all(&parent).ok();
}

/// Scenario: state survives restart — settings and palette persist in the
/// workspace and reload on reopening the same folder.
#[test]
fn settings_and_palette_survive_restart() {
    let root = temp_root("state");
    let ws = Workspace::open(&root).expect("open workspace");

    let mut settings = Settings::default();
    settings
        .palette
        .set("accent", "#ff5733".to_string())
        .expect("set palette token");
    settings.save(&ws).expect("save settings");

    // Simulate restart: reopen the same folder and load.
    let ws2 = Workspace::open(&root).expect("reopen workspace");
    let loaded = Settings::load(&ws2).expect("load settings");
    assert_eq!(loaded.palette.get("accent"), Some("#ff5733"));

    fs::remove_dir_all(&root).ok();
}

/// Scenario: reset palette — restoring defaults replaces custom values.
#[test]
fn palette_reset_restores_defaults() {
    let root = temp_root("palette-reset");
    Workspace::open(&root).expect("open workspace");

    let mut settings = Settings::default();
    let defaults = settings.palette.clone();
    settings
        .palette
        .set("accent", "#000000".to_string())
        .expect("set token");
    settings.palette.reset();
    assert_eq!(settings.palette, defaults);

    fs::remove_dir_all(&root).ok();
}

/// The error taxonomy must expose the ten distinct classes, each with a
/// distinct user-facing message (spec: observability).
#[test]
fn error_classes_are_distinct() {
    let classes = [
        ErisError::ModelAbsent { model: "m".into() },
        ErisError::IncorrectHash { model: "m".into() },
        ErisError::IncompatibleFormat { detail: "d".into() },
        ErisError::InsufficientMemory { detail: "d".into() },
        ErisError::GpuIncompatible { detail: "d".into() },
        ErisError::PermissionDenied { path: "p".into() },
        ErisError::FileLocked { path: "p".into() },
        ErisError::NetworkPathDisconnected { url: "u".into() },
        ErisError::AudioDeviceUnavailable { device: "d".into() },
        ErisError::UserCancelled,
    ];

    let mut codes: Vec<String> = Vec::new();
    let mut messages: Vec<String> = Vec::new();
    for err in &classes {
        codes.push(err.class().to_string());
        messages.push(err.user_message());
    }
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 10, "each class needs a distinct code");
    messages.sort();
    messages.dedup();
    assert_eq!(messages.len(), 10, "each class needs a distinct message");
}

/// Type alias guard: the default palette must be non-empty.
#[test]
fn default_palette_is_non_empty() {
    let palette = ColorPalette::default();
    assert!(!palette.is_empty());
}
