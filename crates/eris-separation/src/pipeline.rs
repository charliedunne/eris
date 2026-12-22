//! Separation pipeline: stage planning (dependency resolution),
//! execution with progress/cancellation, complement computation,
//! fidelity measurement, and report generation.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use eris_models::category::StemCategory;

use crate::complement::{self, RESIDUAL_EPSILON};
use crate::fidelity::reconstruction_error;
use crate::report::RunReport;
use crate::stage::{Mix, SeparationStage, StageError, StageInputs, Stem};

/// The execution plan for one separation run.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Stage ids in execution order (dependencies first).
    pub stages: Vec<String>,
    /// The user's selection (as requested).
    pub selection: Vec<StemCategory>,
    /// Selected categories no stage can produce, with explanations
    /// (honest availability — never faked).
    pub unavailable: Vec<(StemCategory, String)>,
}

/// Progress updates emitted during execution.
#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    /// Stages completed so far.
    pub stage_done: usize,
    /// Total stages in the plan.
    pub total_stages: usize,
    /// Completion percentage (0-100).
    pub percent: f64,
    /// Estimated seconds remaining (from measured stage pace), if any.
    pub eta_seconds: Option<f64>,
    /// Optional note about the just-completed stage.
    pub note: String,
}

/// The result of a completed separation run.
#[derive(Debug, Clone)]
pub struct SeparationResult {
    /// Selected stems produced (the export set, including children).
    pub stems: BTreeMap<StemCategory, Stem>,
    /// The complement stem, when real residual material remained.
    pub other: Option<Stem>,
    /// Relative L2 reconstruction error (deduplicated stems + Other).
    pub fidelity: f64,
    /// The run report.
    pub report: RunReport,
}

/// Pipeline-level failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    /// The user cancelled the run (safe: no results presented).
    Cancelled,
    /// A stage failed.
    StageFailed(StageError),
    /// The input mix is invalid.
    InvalidMix(String),
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PipelineError::Cancelled => f.write_str("cancelled by the user"),
            PipelineError::StageFailed(e) => write!(f, "{e}"),
            PipelineError::InvalidMix(d) => write!(f, "invalid mix: {d}"),
        }
    }
}

/// The separation pipeline over a registry of stages.
pub struct SeparationPipeline {
    stages: Vec<Arc<dyn SeparationStage>>,
}

impl SeparationPipeline {
    /// Creates a pipeline over the given stages (registration order
    /// matters: the first stage producing a category wins).
    #[must_use]
    pub fn new(stages: Vec<Arc<dyn SeparationStage>>) -> Self {
        Self { stages }
    }

    fn find_stage(&self, id: &str) -> Option<&Arc<dyn SeparationStage>> {
        self.stages.iter().find(|s| s.id() == id)
    }

    /// Plans the run for the given selection: resolves stage
    /// dependencies transitively (internal stages run automatically)
    /// and records unavailable categories honestly.
    #[must_use]
    pub fn plan(&self, selection: &[StemCategory]) -> Plan {
        let mut order: Vec<String> = Vec::new();
        let mut state: HashMap<String, u8> = HashMap::new(); // 1=visiting, 2=done
        let mut unavailable: Vec<(StemCategory, String)> = Vec::new();
        let mut missing_deps: Vec<String> = Vec::new();

        // Visit the stage producing each selected category, pulling in
        // prerequisites transitively.
        for category in selection {
            match self.stages.iter().find(|s| s.produces().contains(category)) {
                Some(stage) => self.visit(stage.id(), &mut state, &mut order, &mut missing_deps),
                None => unavailable.push((
                    *category,
                    format!(
                        "No installed model or stage provides the '{category}' category. \
                         Install a model that declares this capability to enable it."
                    ),
                )),
            }
        }

        // Missing prerequisites make their dependents unusable.
        for dep in &missing_deps {
            for category in selection {
                let Some(stage) = self.stages.iter().find(|s| s.produces().contains(category))
                else {
                    continue;
                };
                if stage.requires().iter().any(|r| r == dep)
                    && !unavailable.iter().any(|(c, _)| c == category)
                {
                    unavailable.push((*category, format!("depends on missing stage '{dep}'")));
                }
            }
        }

        Plan {
            stages: order,
            selection: selection.to_vec(),
            unavailable,
        }
    }

    /// Depth-first visit with cycle protection.
    fn visit(
        &self,
        id: &str,
        state: &mut HashMap<String, u8>,
        order: &mut Vec<String>,
        missing: &mut Vec<String>,
    ) {
        match state.get(id) {
            Some(2) => return,
            // Cycle: stop (honest: the stage is simply not planned).
            Some(1) => return,
            _ => {}
        }
        let Some(stage) = self.find_stage(id) else {
            missing.push(id.to_string());
            return;
        };
        state.insert(id.to_string(), 1);
        for dep in stage.requires() {
            self.visit(&dep, state, order, missing);
        }
        state.insert(id.to_string(), 2);
        order.push(id.to_string());
    }

    /// Executes the plan over the mix, honoring cancellation and
    /// emitting progress updates.
    ///
    /// # Errors
    ///
    /// Returns [`PipelineError::Cancelled`] on cancellation (no partial
    /// results are presented as valid), [`PipelineError::StageFailed`]
    /// on stage failure, or [`PipelineError::InvalidMix`] for an empty
    /// mix.
    pub fn execute(
        &self,
        plan: &Plan,
        mix: &Mix,
        cancel: &AtomicBool,
        on_progress: &dyn Fn(ProgressUpdate),
    ) -> Result<SeparationResult, PipelineError> {
        let run_id = RunReport::new_run_id();
        self.execute_with_run_id(plan, mix, &run_id, cancel, on_progress)
    }

    /// Executes the plan with a caller-provided run id (e.g. the id of
    /// a persisted [`crate::job::JobState`], so job and report share
    /// one identity).
    ///
    /// # Errors
    ///
    /// Same as [`SeparationPipeline::execute`].
    pub fn execute_with_run_id(
        &self,
        plan: &Plan,
        mix: &Mix,
        run_id: &str,
        cancel: &AtomicBool,
        on_progress: &dyn Fn(ProgressUpdate),
    ) -> Result<SeparationResult, PipelineError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(PipelineError::Cancelled);
        }
        if mix.frames() == 0 {
            return Err(PipelineError::InvalidMix(
                "the mix contains no audio".to_string(),
            ));
        }

        let started = Instant::now();
        let started_unix = unix_now();
        let total = plan.stages.len();
        let mut stage_outputs: BTreeMap<String, Vec<Stem>> = BTreeMap::new();
        // Produced stems by category (first stage in plan order wins).
        let mut produced: BTreeMap<StemCategory, Stem> = BTreeMap::new();

        for (index, stage_id) in plan.stages.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(PipelineError::Cancelled);
            }
            let stage = self.find_stage(stage_id).ok_or_else(|| {
                PipelineError::StageFailed(StageError {
                    stage: stage_id.clone(),
                    detail: "stage not registered".to_string(),
                })
            })?;

            let inputs = StageInputs {
                mix,
                prerequisites: &stage_outputs,
                cancel,
            };
            let stems = stage.run(inputs).map_err(PipelineError::StageFailed)?;
            for stem in stems {
                produced
                    .entry(stem.category)
                    .or_insert_with(|| stem.clone());
                stage_outputs
                    .entry(stage_id.clone())
                    .or_default()
                    .push(stem);
            }

            let done = index + 1;
            let elapsed = started.elapsed().as_secs_f64();
            let eta = if done > 0 && total > done {
                Some(elapsed / done as f64 * (total - done) as f64)
            } else if done >= total {
                Some(0.0)
            } else {
                None
            };
            on_progress(ProgressUpdate {
                stage_done: done,
                total_stages: total,
                percent: done as f64 / total.max(1) as f64 * 100.0,
                eta_seconds: eta,
                note: format!("stage '{stage_id}' completed"),
            });
        }

        // Resolve the selected (export) stems.
        let mut selected: BTreeMap<StemCategory, Stem> = BTreeMap::new();
        for category in &plan.selection {
            if let Some(stem) = produced.get(category) {
                selected.insert(*category, stem.clone());
            }
        }

        // Complement: de-duplicated selection, residual, real-substance
        // check (never artificial silence).
        let selection_keys: Vec<StemCategory> = selected.keys().copied().collect();
        let deduped = complement::dedupe_selection(&selection_keys);
        let deduped_stems: Vec<&Stem> = deduped.iter().filter_map(|c| selected.get(c)).collect();
        let residual = complement::residual(mix, &deduped_stems);

        let mut limitations: Vec<String> = Vec::new();
        for (category, reason) in &plan.unavailable {
            limitations.push(format!("category '{category}' unavailable: {reason}"));
        }

        let other = if complement::has_real_substance(&residual, RESIDUAL_EPSILON) {
            Some(Stem {
                category: StemCategory::Other,
                samples: residual,
                sample_rate: mix.sample_rate,
                channels: mix.channels,
            })
        } else {
            limitations.push(
                "Other not generated: no substantial residual material remains after the \
                 selected stems (no artificial silent file is produced)."
                    .to_string(),
            );
            None
        };

        let fidelity = reconstruction_error(mix, &deduped_stems, other.as_ref());

        let produced_stems: Vec<String> = selected
            .keys()
            .map(|c| c.as_str().to_string())
            .chain(other.as_ref().map(|o| o.category.as_str().to_string()))
            .collect();

        let report = RunReport {
            run_id: run_id.to_string(),
            started_unix,
            finished_unix: unix_now(),
            mix_frames: mix.frames(),
            mix_sample_rate: mix.sample_rate,
            mix_channels: mix.channels,
            selection: plan.selection.clone(),
            stages_used: plan.stages.clone(),
            produced_stems,
            unavailable_categories: plan.unavailable.clone(),
            limitations,
            fidelity_error: fidelity,
            cancelled: false,
            backend_description: format!("pipeline stages: {}", plan.stages.join(", ")),
        };

        Ok(SeparationResult {
            stems: selected,
            other,
            fidelity,
            report,
        })
    }
}

/// Current Unix time in seconds.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
