//! Verification tests for the `app-ui` capability (derived from
//! `specs/app-ui/spec.md` scenarios). The state machine is driven
//! headless — no window required (the Slint layer binds to it).

use std::path::PathBuf;

use eris_core::error::ErisError;
use eris_models::category::StemCategory;
use eris_models::registry::ModelRecord;
use eris_ui::state::{AppState, Screen, TrackAction};

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-ui-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// A structurally valid model record with a permissive weights license.
fn fake_record(id: &str, capabilities: Vec<StemCategory>) -> ModelRecord {
    ModelRecord {
        id: id.to_string(),
        name: "Test model".to_string(),
        origin: "https://example.com/model".to_string(),
        version: "1.0.0".to_string(),
        code_license: "MIT".to_string(),
        weights_license: "MIT".to_string(),
        author: "tester".to_string(),
        capabilities,
        sha256: "ab".repeat(32),
        filename: format!("{id}.onnx"),
    }
}

/// A stem row for player tests.
fn stem(name: &str) -> eris_ui::state::StemRow {
    eris_ui::state::StemRow {
        name: name.to_string(),
        path: format!("stems/{name}.wav"),
        muted: false,
        gain: 1.0,
        menu: Vec::new(),
    }
}

/// Scenario: new user flow — every workflow step reachable in order.
#[test]
fn workflow_screens_in_order() {
    let root = temp_root("flow");
    let mut app = AppState::new();
    assert_eq!(app.screen(), Screen::WorkspaceSelect);

    app.open_workspace(&root).expect("open workspace");
    assert_eq!(app.screen(), Screen::Ingest);

    app.import_input(std::path::Path::new("song.wav"))
        .expect("import");
    assert_eq!(app.screen(), Screen::TrackSelect);
    assert_eq!(app.input_path(), Some(std::path::Path::new("song.wav")));

    // No models installed: nothing selectable, start refused.
    assert!(app.selection().is_empty());
    assert!(!app.can_start());
    assert!(app.start().is_err());

    // With a registered model the flow completes.
    let mut registry =
        eris_models::registry::ModelRegistry::load(app.workspace().expect("workspace"))
            .expect("registry");
    registry
        .register(&fake_record("test-vocals", vec![StemCategory::Vocals]))
        .expect("register");
    registry
        .save(app.workspace().expect("workspace"))
        .expect("save");
    app.refresh_categories();
    assert!(app.toggle_category(StemCategory::Vocals).expect("toggle"));
    assert_eq!(app.selection(), vec![StemCategory::Vocals]);
    assert!(app.can_start());

    app.start().expect("start");
    assert_eq!(app.screen(), Screen::Running);
    assert!(app.is_running());

    app.on_progress(42.0, Some(10.0), "separating vocals");
    let p = app.progress().expect("progress");
    assert_eq!(p.percent, 42.0);
    assert_eq!(p.eta_seconds, Some(10.0));

    app.finish_run(vec![stem("vocals")]);
    assert!(!app.is_running());
    assert_eq!(app.screen(), Screen::Player);
    assert_eq!(app.stems().len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: disabled categories are unselectable and explained.
#[test]
fn disabled_categories_unselectable_and_explained() {
    let root = temp_root("disabled");
    let mut app = AppState::new();
    app.open_workspace(&root).expect("open workspace");
    app.import_input(std::path::Path::new("song.wav"))
        .expect("import");

    // Empty registry: every category disabled, each with an explanation.
    assert!(!app.categories().is_empty());
    let rows: Vec<(StemCategory, bool, String)> = app
        .categories()
        .iter()
        .map(|r| (r.category, r.enabled, r.explanation.clone()))
        .collect();
    for (category, enabled, explanation) in rows {
        assert!(!enabled, "{category:?} must be disabled without models");
        assert!(
            !explanation.is_empty(),
            "{category:?} disabled but unexplained"
        );
        // Unselectable: toggling changes nothing.
        let changed = app.toggle_category(category).expect("toggle");
        assert!(!changed, "disabled category must not toggle");
    }
    assert!(app.selection().is_empty());
    // And no files were produced (nothing ran).
    assert!(app.stems().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: an enabled category (validated model) is selectable.
#[test]
fn enabled_category_selectable_with_registered_model() {
    let root = temp_root("enabled");
    let mut app = AppState::new();
    app.open_workspace(&root).expect("open workspace");
    let ws = app.workspace().expect("workspace").clone();
    let mut registry = eris_models::registry::ModelRegistry::load(&ws).expect("registry");
    registry
        .register(&fake_record(
            "m1",
            vec![StemCategory::Vocals, StemCategory::FullDrums],
        ))
        .expect("register");
    registry.save(&ws).expect("save");

    app.refresh_categories();
    let vocals = app
        .categories()
        .iter()
        .find(|r| r.category == StemCategory::Vocals)
        .expect("vocals row");
    assert!(vocals.enabled);
    assert!(
        vocals.explanation.contains("m1"),
        "explanation names the provider"
    );

    // Toggle on -> selected; toggle off -> deselected; toggle on again.
    assert!(app.toggle_category(StemCategory::Vocals).expect("toggle"));
    assert_eq!(app.selection(), vec![StemCategory::Vocals]);
    assert!(app.toggle_category(StemCategory::Vocals).expect("toggle"));
    assert!(app.selection().is_empty());
    assert!(app.toggle_category(StemCategory::Vocals).expect("toggle"));
    assert_eq!(app.selection(), vec![StemCategory::Vocals]);
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: cancel control available at any moment during a run.
#[test]
fn progress_updates_and_cancel_mid_run() {
    let root = temp_root("cancel");
    let mut app = AppState::new();
    app.open_workspace(&root).expect("open workspace");
    app.import_input(std::path::Path::new("song.wav"))
        .expect("import");
    let ws = app.workspace().expect("workspace").clone();
    let mut registry = eris_models::registry::ModelRegistry::load(&ws).expect("registry");
    registry
        .register(&fake_record("m1", vec![StemCategory::Vocals]))
        .expect("register");
    registry.save(&ws).expect("save");
    app.refresh_categories();
    app.toggle_category(StemCategory::Vocals).expect("toggle");

    app.start().expect("start");
    assert!(app.is_running());
    app.on_progress(10.0, None, "working");
    assert!(!app.cancel_requested());
    app.cancel();
    assert!(app.cancel_requested(), "cancel must be requestable mid-run");
    // Cancelled run fails cleanly: no partial results presented as valid.
    app.fail_run(&ErisError::UserCancelled);
    assert!(!app.is_running());
    assert!(app.stems().is_empty());
    assert!(app.error().is_some());
    assert_eq!(app.error().expect("error").class, "user_cancelled");
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: palette edit persists in the workspace and resets.
#[test]
fn palette_edit_persist_and_reset() {
    let root = temp_root("palette");
    let mut app = AppState::new();
    app.open_workspace(&root).expect("open workspace");

    // Default palette ships with the app.
    assert_eq!(app.palette().get("accent"), Some("#4f9dff"));

    // Edit a token: immediate effect + persisted.
    app.set_palette_token("accent", "#ff8800")
        .expect("set token");
    assert_eq!(app.palette().get("accent"), Some("#ff8800"));
    let reloaded =
        eris_core::settings::Settings::load(app.workspace().expect("workspace")).expect("reload");
    assert_eq!(
        reloaded.palette.get("accent"),
        Some("#ff8800"),
        "palette must persist inside the workspace"
    );

    // Invalid value rejected, palette unchanged.
    let err = app
        .set_palette_token("accent", "not-a-color")
        .expect_err("invalid color must fail");
    assert!(matches!(err, ErisError::IncompatibleFormat { .. }));
    assert_eq!(app.palette().get("accent"), Some("#ff8800"));

    // Reset restores the shipped defaults (and persists).
    app.reset_palette().expect("reset");
    assert_eq!(app.palette().get("accent"), Some("#4f9dff"));
    let reloaded =
        eris_core::settings::Settings::load(app.workspace().expect("workspace")).expect("reload");
    assert_eq!(reloaded.palette.get("accent"), Some("#4f9dff"));
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: all ten error classes render distinct surfaces.
#[test]
fn error_surfaces_distinct_for_all_ten_classes() {
    let errors = vec![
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
    let mut app = AppState::new();
    let mut seen_titles: Vec<String> = Vec::new();
    let mut seen_messages: Vec<String> = Vec::new();
    let mut seen_classes: Vec<&'static str> = Vec::new();

    for err in &errors {
        let surface = app.show_error(err);
        assert!(!surface.title.is_empty());
        assert!(!surface.message.is_empty());
        assert_eq!(surface.class, err.class());
        seen_titles.push(surface.title.clone());
        seen_messages.push(surface.message.clone());
        seen_classes.push(surface.class);
    }
    assert_eq!(seen_classes.len(), 10);
    // Every class distinct, every title distinct, every message distinct.
    let mut sorted = seen_classes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 10, "error classes must be distinct");
    let mut t = seen_titles.clone();
    t.sort();
    t.dedup();
    assert_eq!(t.len(), 10, "titles must be distinct per class");
    let mut m = seen_messages.clone();
    m.sort();
    m.dedup();
    assert_eq!(m.len(), 10, "messages must be distinct per class");

    // Dismissal clears the surface.
    app.dismiss_error();
    assert!(app.error().is_none());
}

/// Scenario: per-track options menu with unavailable entries disabled
/// and explained; mix export present.
#[test]
fn track_menu_disabled_options_explained() {
    let mut app = AppState::new();
    app.finish_run(vec![stem("vocals"), stem("bass")]);
    assert!(app.has_mix_export(), "mix export option must be present");

    let menu = app.track_menu(0);
    assert_eq!(menu.len(), 3);
    let audio = &menu[0];
    assert_eq!(audio.action, TrackAction::ExportAudio);
    assert!(audio.available);

    let midi = &menu[1];
    assert_eq!(midi.action, TrackAction::ExportMidi);
    assert!(
        !midi.available,
        "MIDI export needs a verified transcription model"
    );
    assert!(
        !midi.explanation.is_empty(),
        "disabled option must be explained"
    );

    let analysis = &menu[2];
    assert_eq!(analysis.action, TrackAction::Analysis);
    assert!(analysis.available, "baseline analysis is always available");

    // Once a verified transcription model exists, MIDI export enables.
    app.set_transcription_verified(true);
    let menu = app.track_menu(0);
    assert!(menu[1].available);
    assert!(menu[1].explanation.is_empty());
}

/// Design-system conformance: the Slint source uses only palette
/// tokens — no hard-coded hex colors (docs/design-system.md rule 1).
#[test]
fn palette_tokens_are_the_only_colors() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/app.slint");
    let source =
        std::fs::read_to_string(&path).expect("app.slint must exist (design-system conformance)");
    // No #rrggbb literals anywhere in the UI source.
    let bytes = source.as_bytes();
    let mut i = 0;
    while i + 7 <= bytes.len() {
        if bytes[i] == b'#' && bytes[i + 1..i + 7].iter().all(|b| b.is_ascii_hexdigit()) {
            panic!(
                "hard-coded hex color at byte {i}: {:?}",
                &source[i..(i + 7).min(source.len())]
            );
        }
        i += 1;
    }
}
