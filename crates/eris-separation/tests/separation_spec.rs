//! Verification tests for the `stem-separation` capability
//! (derived from `specs/stem-separation/spec.md`).
//!
//! The pipeline is verified with deterministic partition stages
//! (exact mathematical splits of the mix) — the report labels the
//! stages used, so verification runs are never mistaken for real model
//! separations (honesty rule).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use eris_models::category::StemCategory;
use eris_separation::fidelity::reconstruction_error;
use eris_separation::job::JobState;
use eris_separation::pipeline::{PipelineError, ProgressUpdate, SeparationPipeline};
use eris_separation::stage::{
    DependentStage, Mix, PartitionStage, SeparationStage, StageError, StageInputs,
};

/// A mono 44.1 kHz test mix of `frames` samples (deterministic pattern).
fn test_mix(frames: usize) -> Mix {
    let samples: Vec<f32> = (0..frames).map(|i| ((i as f32) * 0.01).sin()).collect();
    Mix {
        samples,
        sample_rate: 44100,
        channels: 1,
    }
}

/// A pipeline with partition stages covering vocals/drums/bass.
fn test_pipeline() -> SeparationPipeline {
    let stages: Vec<Arc<dyn SeparationStage>> = vec![Arc::new(PartitionStage::new(
        "test-parts",
        vec![
            (StemCategory::Vocals, 0),
            (StemCategory::FullDrums, 1),
            (StemCategory::Bass, 2),
        ],
    ))];
    SeparationPipeline::new(stages)
}

/// Scenario: only vocals selected — export vocals + Other (everything
/// that is not voice).
#[test]
fn vocals_only_exports_vocals_and_other() {
    let pipeline = test_pipeline();
    let mix = test_mix(300);
    let plan = pipeline.plan(&[StemCategory::Vocals]);
    assert!(plan.unavailable.is_empty());

    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");

    assert!(result.stems.contains_key(&StemCategory::Vocals));
    let other = result.other.expect("Other must be generated");
    assert_eq!(other.category, StemCategory::Other);

    // Exact complement check: vocals + other == mix within float noise.
    let vocals = &result.stems[&StemCategory::Vocals];
    for (i, (&o, &v)) in other.samples.iter().zip(vocals.samples.iter()).enumerate() {
        assert!(
            (o + v - mix.samples[i]).abs() < 1e-5,
            "sample {i}: other+vocals != mix"
        );
    }
}

/// Scenario: only drums selected — full drums + Other.
#[test]
fn drums_only_exports_drums_and_other() {
    let pipeline = test_pipeline();
    let mix = test_mix(300);
    let plan = pipeline.plan(&[StemCategory::FullDrums]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");
    assert!(result.stems.contains_key(&StemCategory::FullDrums));
    assert!(result.other.is_some());
    assert!(
        result.fidelity < 1e-3,
        "fidelity must stay within tolerance"
    );
}

/// Scenario: several instruments selected — Other contains everything
/// that was not selected.
#[test]
fn several_selected_other_is_the_complement() {
    let pipeline = test_pipeline();
    let mix = test_mix(600);
    let plan = pipeline.plan(&[StemCategory::Vocals, StemCategory::Bass]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");

    let other = result
        .other
        .expect("Other must exist for partial selection");
    // Other must equal mix - (vocals + bass) sample-exactly.
    let vocals = &result.stems[&StemCategory::Vocals];
    let bass = &result.stems[&StemCategory::Bass];
    for (i, &o) in other.samples.iter().enumerate() {
        let expected = mix.samples[i] - vocals.samples[i] - bass.samples[i];
        assert!((o - expected).abs() < 1e-5, "sample {i}");
    }
}

/// Scenario: all categories selected — Other only if real residual
/// remains (the deterministic partition covers the whole mix, so no
/// substantial residual may exist and no artificial silence may be
/// produced).
#[test]
fn all_selected_no_artificial_silent_other() {
    let pipeline = test_pipeline();
    let mix = test_mix(300);
    let plan = pipeline.plan(&[
        StemCategory::Vocals,
        StemCategory::FullDrums,
        StemCategory::Bass,
    ]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");

    assert!(
        result.other.is_none(),
        "no artificial silent Other may be generated when no real residual remains"
    );
    assert!(
        result
            .report
            .limitations
            .iter()
            .any(|l| l.to_lowercase().contains("residual"))
    );
}

/// Scenario: category without a model/stage — disabled/explained, no
/// file, limitation recorded (integrity rule).
#[test]
fn unavailable_category_is_reported_not_faked() {
    let pipeline = test_pipeline();
    let mix = test_mix(120);
    let plan = pipeline.plan(&[StemCategory::Vocals, StemCategory::Piano]);

    let piano = plan
        .unavailable
        .iter()
        .find(|(c, _)| *c == StemCategory::Piano)
        .expect("piano must be reported unavailable");
    assert!(
        !piano.1.is_empty(),
        "unavailability must carry an explanation"
    );

    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");
    assert!(!result.stems.contains_key(&StemCategory::Piano));
    assert!(
        result
            .report
            .unavailable_categories
            .iter()
            .any(|(c, _)| *c == StemCategory::Piano),
        "report must record the limitation"
    );
}

/// Scenario: no duplicated material when a parent and its child are
/// selected together: the child (kick) is a component INSIDE the parent
/// (drums), so the complement counts the parent only — the child is
/// exported but never double-counted in the reconstruction.
#[test]
fn parent_and_child_not_double_counted() {
    let stage = SubsetStage {
        id: "drum-subset",
        parent: StemCategory::FullDrums,
        child: StemCategory::Kick,
        child_factor: 0.5,
    };
    let pipeline = SeparationPipeline::new(vec![Arc::new(stage)]);
    let mix = test_mix(300);
    let plan = pipeline.plan(&[StemCategory::FullDrums, StemCategory::Kick]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");

    // Both stems are produced/exported.
    assert!(result.stems.contains_key(&StemCategory::FullDrums));
    assert!(result.stems.contains_key(&StemCategory::Kick));
    let other = result.other.expect("partial selection must have Other");

    // Fidelity uses the deduplicated set (kick excluded: inside drums).
    let drums = &result.stems[&StemCategory::FullDrums];
    let err_deduped = reconstruction_error(&mix, &[drums], Some(&other));
    assert!(
        err_deduped < 1e-3,
        "deduplicated reconstruction must be exact, got {err_deduped}"
    );

    // Double-counting the kick inside the parent MUST break the
    // reconstruction — proving the complement does not duplicate it.
    let kick = &result.stems[&StemCategory::Kick];
    let err_double = reconstruction_error(&mix, &[drums, kick], Some(&other));
    assert!(
        err_double > 1e-3,
        "double-counted reconstruction must degrade, got {err_double}"
    );
}

/// Scenario: internal stages run even when their outputs were not
/// selected (dependency resolution is hidden from the user).
#[test]
fn internal_stages_run_automatically() {
    let ran = Arc::new(AtomicUsize::new(0));
    let ran_clone = Arc::clone(&ran);

    // Stage A produces an internal stem; stage B (selected) requires A.
    let stage_a: Arc<dyn SeparationStage> = Arc::new(CountingStage {
        id: "stage-a",
        produces: vec![StemCategory::Noise],
        requires: vec![],
        counter: Arc::clone(&ran_clone),
    });
    let stage_b: Arc<dyn SeparationStage> = Arc::new(DependentStage {
        id: "stage-b",
        requires: vec!["stage-a".to_string()],
        produces: vec![StemCategory::VocalEffects],
    });
    let pipeline = SeparationPipeline::new(vec![stage_a, stage_b]);

    let mix = test_mix(120);
    // User selects ONLY vocal effects (an internal-stage result).
    let plan = pipeline.plan(&[StemCategory::VocalEffects]);
    assert!(
        plan.stages.iter().any(|s| s == "stage-a"),
        "prerequisite stage must be planned automatically"
    );

    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");
    assert_eq!(ran.load(Ordering::SeqCst), 1, "stage-a must have run");
    assert!(result.stems.contains_key(&StemCategory::VocalEffects));
}

/// Scenario: cancel mid-run — clean stop, no results presented as
/// valid, user-cancellation class.
#[test]
fn cancellation_stops_cleanly() {
    let pipeline = test_pipeline();
    let mix = test_mix(120);
    let plan = pipeline.plan(&[StemCategory::Vocals]);

    let cancel = AtomicBool::new(true); // cancel before start
    let err = pipeline
        .execute(&plan, &mix, &cancel, &noop_progress)
        .expect_err("must be cancelled");
    assert!(matches!(err, PipelineError::Cancelled));
}

/// Scenario: progress reporting — percentage and ETA updates arrive.
#[test]
fn progress_updates_are_reported() {
    let pipeline = test_pipeline();
    let mix = test_mix(120);
    let plan = pipeline.plan(&[StemCategory::Vocals, StemCategory::Bass]);

    let updates = std::sync::Mutex::new(Vec::new());
    let collector = |u: ProgressUpdate| updates.lock().unwrap().push(u);

    let _ = pipeline.execute(&plan, &mix, &AtomicBool::new(false), &collector);
    let seen = updates.lock().unwrap();
    assert!(!seen.is_empty(), "progress updates must be emitted");
    let percents: Vec<f64> = seen.iter().map(|u| u.percent).collect();
    for w in percents.windows(2) {
        assert!(w[1] >= w[0], "percent must be monotonic");
    }
    assert!(
        percents.last().copied().unwrap_or(0.0) >= 99.9,
        "final percent must reach 100"
    );
}

/// Scenario: run report — content test (stages used, fidelity, honest
/// labeling).
#[test]
fn run_report_is_complete_and_honest() {
    let pipeline = test_pipeline();
    let mix = test_mix(240);
    let plan = pipeline.plan(&[StemCategory::Vocals]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");

    let report = &result.report;
    assert!(!report.run_id.is_empty());
    assert!(report.stages_used.iter().any(|s| s == "test-parts"));
    assert!(report.fidelity_error < 1e-3);
    assert!(!report.produced_stems.is_empty());
    assert!(!report.cancelled);
    // Honest labeling: the deterministic verification stage is named.
    assert!(
        report
            .backend_description
            .to_lowercase()
            .contains("deterministic")
            || report.stages_used.iter().any(|s| s.contains("test")),
        "verification runs must be honestly labeled"
    );
}

/// Job state persistence supports recovery/inspection of runs.
#[test]
fn job_state_roundtrips() {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-sep-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let ws = eris_core::workspace::Workspace::open(&dir).expect("ws");

    let state = JobState::new("run-1", &[StemCategory::Vocals], 3);
    state.save(&ws).expect("save job state");
    let loaded = JobState::load(&ws, "run-1").expect("load job state");
    assert_eq!(loaded.run_id, "run-1");
    assert_eq!(loaded.total_stages, 3);
    assert_eq!(loaded.selection, vec![StemCategory::Vocals]);

    std::fs::remove_dir_all(&dir).ok();
}

/// Reconstruction error metric sanity on the deterministic stage.
#[test]
fn fidelity_metric_is_tiny_for_exact_partition() {
    let pipeline = test_pipeline();
    let mix = test_mix(600);
    let plan = pipeline.plan(&[StemCategory::Vocals]);
    let result = pipeline
        .execute(&plan, &mix, &AtomicBool::new(false), &noop_progress)
        .expect("execute");
    assert!(result.fidelity < 1e-3);
    // And the metric function itself agrees with the result.
    let stems: Vec<&eris_separation::stage::Stem> = result.stems.values().collect();
    let direct = reconstruction_error(&mix, &stems, result.other.as_ref());
    assert!((direct - result.fidelity).abs() < 1e-9);
}

/// A stage producing a parent stem and a child stem that is a scaled
/// component INSIDE the parent (models the real kick-within-drums
/// relationship).
struct SubsetStage {
    id: &'static str,
    parent: StemCategory,
    child: StemCategory,
    child_factor: f32,
}

impl SeparationStage for SubsetStage {
    fn id(&self) -> &str {
        self.id
    }
    fn produces(&self) -> Vec<StemCategory> {
        vec![self.parent, self.child]
    }
    fn requires(&self) -> Vec<String> {
        vec![]
    }
    fn run(
        &self,
        inputs: StageInputs<'_>,
    ) -> Result<Vec<eris_separation::stage::Stem>, StageError> {
        let ch = usize::from(inputs.mix.channels);
        let frames = inputs.mix.frames();
        // Parent: even frames of the mix (odd frames zeroed).
        let mut parent_samples = vec![0.0f32; frames * ch];
        for f in (0..frames).step_by(2) {
            for c in 0..ch {
                parent_samples[f * ch + c] = inputs.mix.samples[f * ch + c];
            }
        }
        // Child: a scaled component inside the parent's frames.
        let child_samples: Vec<f32> = parent_samples
            .iter()
            .map(|&s| s * self.child_factor)
            .collect();
        Ok(vec![
            eris_separation::stage::Stem {
                category: self.parent,
                samples: parent_samples,
                sample_rate: inputs.mix.sample_rate,
                channels: inputs.mix.channels,
            },
            eris_separation::stage::Stem {
                category: self.child,
                samples: child_samples,
                sample_rate: inputs.mix.sample_rate,
                channels: inputs.mix.channels,
            },
        ])
    }
}

fn noop_progress(_u: ProgressUpdate) {}

/// A stage that counts its invocations (for dependency tests).
struct CountingStage {
    id: &'static str,
    produces: Vec<StemCategory>,
    requires: Vec<String>,
    counter: Arc<AtomicUsize>,
}

impl SeparationStage for CountingStage {
    fn id(&self) -> &str {
        self.id
    }
    fn produces(&self) -> Vec<StemCategory> {
        self.produces.clone()
    }
    fn requires(&self) -> Vec<String> {
        self.requires.clone()
    }
    fn run(
        &self,
        inputs: StageInputs<'_>,
    ) -> Result<Vec<eris_separation::stage::Stem>, StageError> {
        self.counter.fetch_add(1, Ordering::SeqCst);
        // Produce one frame-zero stem per category (deterministic).
        let frames = inputs.mix.frames();
        Ok(self
            .produces
            .iter()
            .map(|c| eris_separation::stage::Stem {
                category: *c,
                samples: vec![0.0; frames * usize::from(inputs.mix.channels)],
                sample_rate: inputs.mix.sample_rate,
                channels: inputs.mix.channels,
            })
            .collect())
    }
}
