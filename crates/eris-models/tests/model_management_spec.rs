//! Verification tests for the `model-management` capability
//! (derived from `specs/model-management/spec.md` scenarios).
//!
//! Task 3.1: these tests are written before the implementation exists.
//! All tests are hermetic: no network access (installation receives the
//! model contents as input).

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;
use eris_models::install::{InstallRequest, install_model, remove_model, update_model};
use eris_models::license::{LicenseTier, classify_weights_license};
use eris_models::registry::{ModelRecord, ModelRegistry};

/// Creates a fresh temporary workspace root for a test.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-models-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// Builds a valid sample record with the given id, capabilities, and
/// weights license. The hash is computed from the provided contents.
fn sample_record(
    id: &str,
    caps: Vec<StemCategory>,
    weights_license: &str,
    contents: &[u8],
) -> ModelRecord {
    ModelRecord {
        id: id.to_string(),
        name: format!("Sample {id}"),
        origin: "https://example.org/models".to_string(),
        version: "1.0.0".to_string(),
        code_license: "MIT".to_string(),
        weights_license: weights_license.to_string(),
        author: "Sample Author".to_string(),
        capabilities: caps,
        sha256: eris_models::sha256_hex(contents),
        filename: format!("{id}.onnx"),
    }
}

/// Scenario: model registered after install — the registry preserves all
/// provenance fields (origin, version, code vs weights licenses, author,
/// capabilities).
#[test]
fn registry_roundtrip_preserves_provenance() {
    let root = temp_root("roundtrip");
    let ws = Workspace::open(&root).expect("open workspace");

    let record = sample_record("mbr-vocals", vec![StemCategory::Vocals], "MIT", b"weights");
    let mut registry = ModelRegistry::load(&ws).expect("load registry");
    registry.register(&record).expect("register");
    registry.save(&ws).expect("save registry");

    let reloaded = ModelRegistry::load(&ws).expect("reload registry");
    let got = reloaded.get("mbr-vocals").expect("record present");
    assert_eq!(got.origin, "https://example.org/models");
    assert_eq!(got.version, "1.0.0");
    assert_eq!(got.code_license, "MIT");
    assert_eq!(got.weights_license, "MIT");
    assert_eq!(got.author, "Sample Author");
    assert_eq!(got.capabilities, vec![StemCategory::Vocals]);
    assert_eq!(got.sha256, eris_models::sha256_hex(b"weights"));

    std::fs::remove_dir_all(&root).ok();
}

/// Fail-closed: registration requires complete provenance and a
/// well-formed hash.
#[test]
fn registration_requires_complete_provenance() {
    let root = temp_root("provenance");
    let ws = Workspace::open(&root).expect("open workspace");

    let mut record = sample_record("bad-author", vec![], "MIT", b"x");
    record.author = String::new();
    let mut registry = ModelRegistry::load(&ws).expect("load");
    let err = registry
        .register(&record)
        .expect_err("empty author must fail");
    assert!(matches!(err, ErisError::IncompatibleFormat { .. }));

    let mut record2 = sample_record("bad-hash", vec![], "MIT", b"x");
    record2.sha256 = "not-a-hash".to_string();
    let err2 = registry
        .register(&record2)
        .expect_err("malformed hash must fail");
    assert!(matches!(err2, ErisError::IncompatibleFormat { .. }));

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: user installs a model — the file is written inside the
/// workspace and the model is registered.
#[test]
fn install_happy_path() {
    let root = temp_root("install");
    let ws = Workspace::open(&root).expect("open workspace");

    let contents = b"fake-model-bytes".to_vec();
    let record = sample_record(
        "scnet",
        vec![StemCategory::Vocals, StemCategory::Bass],
        "MIT",
        &contents,
    );

    let req = InstallRequest {
        record,
        contents: &contents,
        accept_non_commercial: false,
    };
    install_model(&ws, &req).expect("install must succeed");

    // File exists inside the workspace models directory.
    assert!(ws.models_dir().join("scnet.onnx").exists());

    // Registered in the registry.
    let registry = ModelRegistry::load(&ws).expect("load");
    assert!(registry.contains("scnet"));

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: altered model detected — hash mismatch aborts the install
/// with the incorrect-hash class; nothing is written or registered.
#[test]
fn install_rejects_tampered_contents() {
    let root = temp_root("tampered");
    let ws = Workspace::open(&root).expect("open workspace");

    let contents = b"fake-model-bytes".to_vec();
    let mut record = sample_record("scnet", vec![], "MIT", &contents);
    // Simulate a recorded hash that does not match the actual contents.
    record.sha256 = eris_models::sha256_hex(b"different-bytes");

    let req = InstallRequest {
        record,
        contents: &contents,
        accept_non_commercial: false,
    };
    let err = install_model(&ws, &req).expect_err("hash mismatch must fail");
    assert!(matches!(err, ErisError::IncorrectHash { .. }));

    assert!(!ws.models_dir().join("scnet.onnx").exists());
    let registry = ModelRegistry::load(&ws).expect("load");
    assert!(!registry.contains("scnet"));

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: NC-licensed model offered — non-commercial licenses require
/// explicit acceptance; unknown or research-only terms are blocked.
#[test]
fn license_classification_and_gating() {
    // Permissive.
    assert_eq!(classify_weights_license("MIT"), LicenseTier::Permissive);
    assert_eq!(
        classify_weights_license("Apache-2.0"),
        LicenseTier::Permissive
    );
    assert_eq!(
        classify_weights_license("CC-BY 4.0"),
        LicenseTier::Permissive
    );

    // Non-commercial variants.
    assert_eq!(
        classify_weights_license("CC-BY-NC-SA 4.0"),
        LicenseTier::NonCommercial
    );
    assert_eq!(
        classify_weights_license("non-commercial use only"),
        LicenseTier::NonCommercial
    );

    // Research-only / scientific purposes.
    assert_eq!(
        classify_weights_license("provided only for scientific purposes"),
        LicenseTier::Restrictive
    );

    // Unknown (no license stated).
    assert_eq!(classify_weights_license(""), LicenseTier::Unknown);
    assert_eq!(
        classify_weights_license("all rights reserved"),
        LicenseTier::Unknown
    );

    // Gating behavior.
    let nc = sample_record("nc-model", vec![], "CC-BY-NC-SA 4.0", b"x");
    assert!(eris_models::license_status(&nc, false).is_err());
    assert!(eris_models::license_status(&nc, true).is_ok());

    let unknown = sample_record("unknown-model", vec![], "", b"x");
    assert!(eris_models::license_status(&unknown, true).is_err());
}

/// Scenario: NC install requires explicit acceptance at install time.
#[test]
fn install_nc_requires_acceptance() {
    let root = temp_root("nc-install");
    let ws = Workspace::open(&root).expect("open workspace");

    let contents = b"nc-weights".to_vec();
    let record = sample_record(
        "larsnet",
        vec![StemCategory::Kick],
        "CC-BY-NC 4.0",
        &contents,
    );

    // Without acceptance: blocked with an explanation.
    let req = InstallRequest {
        record: sample_record(
            "larsnet",
            vec![StemCategory::Kick],
            "CC-BY-NC 4.0",
            &contents,
        ),
        contents: &contents,
        accept_non_commercial: false,
    };
    assert!(install_model(&ws, &req).is_err());

    // With explicit acceptance: installed.
    let req_ok = InstallRequest {
        record,
        contents: &contents,
        accept_non_commercial: true,
    };
    install_model(&ws, &req_ok).expect("NC install with acceptance must succeed");

    std::fs::remove_dir_all(&root).ok();
}

/// Fail-closed runtime validation: an installed model altered after
/// install is detected and refused.
#[test]
fn tampered_installed_model_is_refused() {
    let root = temp_root("runtime-check");
    let ws = Workspace::open(&root).expect("open workspace");

    let contents = b"clean-weights".to_vec();
    let record = sample_record("scnet", vec![StemCategory::Bass], "MIT", &contents);
    install_model(
        &ws,
        &InstallRequest {
            record: record.clone(),
            contents: &contents,
            accept_non_commercial: false,
        },
    )
    .expect("install");

    assert!(eris_models::is_usable(&ws, &record, false).is_ok());

    // Simulate alteration after install.
    std::fs::write(ws.models_dir().join("scnet.onnx"), b"altered").expect("alter");
    let status = eris_models::is_usable(&ws, &record, false);
    assert!(status.is_err());
    assert!(status.unwrap_err().to_lowercase().contains("hash"));

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: category without a model is disabled with an explanation;
/// installing a model later enables the category without redesign.
#[test]
fn capability_availability_tracks_models() {
    let root = temp_root("availability");
    let ws = Workspace::open(&root).expect("open workspace");

    let mut registry = ModelRegistry::load(&ws).expect("load");

    // No models: piano disabled with explanation.
    let avail = registry.availability(StemCategory::Piano);
    match &avail {
        eris_models::registry::Availability::Disabled { reason } => {
            assert!(reason.to_lowercase().contains("piano"));
        }
        other => panic!("expected disabled, got {other:?}"),
    }

    // A model with an unusable license does NOT enable the category.
    let blocked = sample_record("blocked-piano", vec![StemCategory::Piano], "", b"x");
    registry.register(&blocked).expect("register blocked");
    assert!(matches!(
        registry.availability(StemCategory::Piano),
        eris_models::registry::Availability::Disabled { .. }
    ));

    // Installing a validated model enables the category.
    let contents = b"piano-weights".to_vec();
    let piano = sample_record("piano-model", vec![StemCategory::Piano], "MIT", &contents);
    registry.register(&piano).expect("register piano");
    match registry.availability(StemCategory::Piano) {
        eris_models::registry::Availability::Enabled { models } => {
            assert!(models.contains(&"piano-model".to_string()));
        }
        other => panic!("expected enabled, got {other:?}"),
    }

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: user removes a model — record and file are removed and the
/// category becomes disabled again; removing an unknown model reports
/// model-absent.
#[test]
fn remove_model_cleans_up() {
    let root = temp_root("remove");
    let ws = Workspace::open(&root).expect("open workspace");

    let contents = b"drum-weights".to_vec();
    let record = sample_record("drums", vec![StemCategory::FullDrums], "MIT", &contents);
    install_model(
        &ws,
        &InstallRequest {
            record: record.clone(),
            contents: &contents,
            accept_non_commercial: false,
        },
    )
    .expect("install");

    remove_model(&ws, "drums").expect("remove");

    let registry = ModelRegistry::load(&ws).expect("load");
    assert!(!registry.contains("drums"));
    assert!(!ws.models_dir().join("drums.onnx").exists());
    assert!(matches!(
        registry.availability(StemCategory::FullDrums),
        eris_models::registry::Availability::Disabled { .. }
    ));

    // Removing an unknown model: model-absent class.
    let err = remove_model(&ws, "ghost").expect_err("unknown model must fail");
    assert!(matches!(err, ErisError::ModelAbsent { .. }));

    std::fs::remove_dir_all(&root).ok();
}

/// Scenario: model update re-verifies the hash; a bad hash leaves the
/// installed file untouched.
#[test]
fn update_model_reverifies_hash() {
    let root = temp_root("update");
    let ws = Workspace::open(&root).expect("open workspace");

    let old_contents = b"v1-weights".to_vec();
    let record = sample_record("upd", vec![StemCategory::Vocals], "MIT", &old_contents);
    install_model(
        &ws,
        &InstallRequest {
            record,
            contents: &old_contents,
            accept_non_commercial: false,
        },
    )
    .expect("install v1");

    // Bad update hash: refused, file unchanged.
    let new_contents = b"v2-weights".to_vec();
    let err = update_model(
        &ws,
        "upd",
        &new_contents,
        &eris_models::sha256_hex(b"wrong"),
    )
    .expect_err("bad hash must fail");
    assert!(matches!(err, ErisError::IncorrectHash { .. }));
    assert_eq!(
        std::fs::read(ws.models_dir().join("upd.onnx")).expect("read"),
        old_contents
    );

    // Good update: file and registry hash updated.
    update_model(
        &ws,
        "upd",
        &new_contents,
        &eris_models::sha256_hex(&new_contents),
    )
    .expect("update v2");
    assert_eq!(
        std::fs::read(ws.models_dir().join("upd.onnx")).expect("read"),
        new_contents
    );
    let registry = ModelRegistry::load(&ws).expect("load");
    assert_eq!(
        registry.get("upd").expect("record").sha256,
        eris_models::sha256_hex(&new_contents)
    );

    std::fs::remove_dir_all(&root).ok();
}
