//! Honest-availability sweep (spec: stem-separation / model-management;
//! task 12.3). Iterates every category and asserts that categories no
//! stage can produce are reported unavailable with an explanation and
//! produce ZERO files — never faked output.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;
use eris_models::registry::{Availability, ModelRegistry};
use eris_separation::pipeline::SeparationPipeline;
use eris_separation::stage::{Mix, PartitionStage, SeparationStage};

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-sweep-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// A 1-second 440 Hz test signal.
fn test_signal() -> Vec<f32> {
    (0..44100)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44100.0).sin())
        .collect()
}

/// Scenario: with an empty registry, EVERY category is disabled and
/// carries an explanation (honest availability rule).
#[test]
fn registry_sweep_all_categories_disabled_with_reasons() {
    let root = temp_root("registry");
    let ws = Workspace::open(&root).expect("workspace");
    let registry = ModelRegistry::load(&ws).expect("registry");

    for category in StemCategory::ALL {
        match registry.availability(*category) {
            Availability::Disabled { reason } => {
                assert!(
                    !reason.trim().is_empty(),
                    "{category:?} is disabled without an explanation"
                );
            }
            other => panic!("{category:?} unexpectedly enabled without models: {other:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Scenario: categories no stage produces are reported unavailable and
/// produce zero files; categories a stage produces are produced (and
/// honestly labeled by the stage id).
#[test]
fn pipeline_sweep_unavailable_categories_produce_zero_files() {
    let root = temp_root("pipeline");
    let ws = Workspace::open(&root).expect("workspace");

    let stage = Arc::new(PartitionStage::new(
        "verification-partition",
        vec![
            (StemCategory::Vocals, 0),
            (StemCategory::FullDrums, 1),
            (StemCategory::Bass, 2),
        ],
    ));
    let produces = stage.produces();
    let pipeline = SeparationPipeline::new(vec![stage]);
    let mix = Mix {
        samples: test_signal(),
        sample_rate: 44100,
        channels: 1,
    };
    let cancel = AtomicBool::new(false);

    // Filenames the caller would write from results (simulated write
    // step): must never contain an unavailable category.
    let mut written: Vec<String> = Vec::new();

    for category in StemCategory::ALL {
        let plan = pipeline.plan(&[*category]);
        let run_id = format!("sweep-{}", category.as_str());
        let result = pipeline
            .execute_with_run_id(
                &plan,
                &mix,
                &run_id,
                &cancel,
                &|_: eris_separation::pipeline::ProgressUpdate| {},
            )
            .unwrap_or_else(|e| panic!("execute {category:?}: {e}"));

        if produces.contains(category) {
            // The verification stage produces it (dev tool, labeled).
            assert!(
                result.stems.contains_key(category),
                "{category:?} must be produced by the stage"
            );
            written.push(format!("{}.wav", category.as_str()));
        } else {
            // Unavailable: honestly reported, zero output.
            assert!(
                plan.unavailable.iter().any(|(c, _)| c == category),
                "{category:?} must be reported unavailable with an explanation"
            );
            let (_, reason) = plan
                .unavailable
                .iter()
                .find(|(c, _)| c == category)
                .expect("listed");
            assert!(
                !reason.trim().is_empty(),
                "{category:?} unavailable without reason"
            );
            assert!(
                !result.stems.contains_key(category),
                "{category:?} must NOT be produced"
            );
        }
    }

    // Zero files for unavailable categories (the sweep wrote nothing
    // for them); produced categories did produce files.
    for category in StemCategory::ALL {
        if !produces.contains(category) {
            let name = format!("{}.wav", category.as_str());
            assert!(
                !written.contains(&name),
                "unavailable category {category:?} produced a file"
            );
        }
    }
    assert!(!written.is_empty(), "sweep must be non-vacuous");
    // The workspace itself stayed clean (no stray writes).
    let entries: Vec<String> = std::fs::read_dir(&root)
        .expect("read root")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert!(
        entries.iter().all(|e| e == ".eris"),
        "unexpected workspace writes: {entries:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
