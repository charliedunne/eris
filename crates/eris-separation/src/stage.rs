//! Separation stages: the interface every separation step implements,
//! plus deterministic stages used for verification.
//!
//! The stage abstraction is the late-connection point for real models:
//! a model-backed stage implements the same trait, so the pipeline,
//! complement logic, fidelity, and reports work unchanged.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use eris_models::category::StemCategory;

/// The input mix to separate (interleaved float32 in [-1, 1]).
#[derive(Debug, Clone)]
pub struct Mix {
    /// Interleaved samples.
    pub samples: Vec<f32>,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
}

impl Mix {
    /// Number of frames (samples per channel).
    #[must_use]
    pub fn frames(&self) -> usize {
        let ch = usize::from(self.channels);
        self.samples.len().checked_div(ch).unwrap_or(0)
    }
}

/// One produced stem (interleaved float32).
#[derive(Debug, Clone)]
pub struct Stem {
    /// The category this stem belongs to.
    pub category: StemCategory,
    /// Interleaved samples (same format as the input mix).
    pub samples: Vec<f32>,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
}

impl Stem {
    /// Number of frames (samples per channel).
    #[must_use]
    pub fn frames(&self) -> usize {
        let ch = usize::from(self.channels);
        self.samples.len().checked_div(ch).unwrap_or(0)
    }
}

/// Inputs handed to a stage at run time.
pub struct StageInputs<'a> {
    /// The original mix.
    pub mix: &'a Mix,
    /// Outputs of prerequisite stages, by stage id.
    pub prerequisites: &'a BTreeMap<String, Vec<Stem>>,
    /// Cancellation flag (stages should honor it for long runs).
    pub cancel: &'a AtomicBool,
}

/// A failure inside a stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageError {
    /// Id of the failing stage.
    pub stage: String,
    /// What went wrong (user-comprehensible detail).
    pub detail: String,
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "stage '{}': {}", self.stage, self.detail)
    }
}

/// One separation step of the pipeline.
pub trait SeparationStage: Send + Sync {
    /// Stable stage identifier.
    fn id(&self) -> &str;

    /// Stem categories this stage directly produces.
    fn produces(&self) -> Vec<StemCategory>;

    /// Ids of stages whose outputs this stage consumes (empty = uses
    /// the mix directly).
    fn requires(&self) -> Vec<String>;

    /// Runs the stage.
    ///
    /// # Errors
    ///
    /// Returns a [`StageError`] when the stage cannot produce its
    /// outputs. Cancellation is reported by the pipeline between
    /// stages; long-running stages should also check
    /// [`StageInputs::cancel`].
    fn run(&self, inputs: StageInputs<'_>) -> Result<Vec<Stem>, StageError>;
}

/// Deterministic verification stage: partitions the mix's frames across
/// categories (frame `f` belongs to category with part index `k` when
/// `f % parts == k`).
///
/// Used by the verification suites and headless E2E checks; reports
/// label the stages used, so verification runs are never mistaken for
/// real model separations.
pub struct PartitionStage {
    /// Stage identifier.
    pub id: String,
    /// (category, part index) pairs; part indices are modulo the number
    /// of pairs. A category listed with several indices receives the
    /// union of those partitions.
    pub parts: Vec<(StemCategory, usize)>,
}

impl PartitionStage {
    /// Creates a partition stage.
    #[must_use]
    pub fn new(id: &str, parts: Vec<(StemCategory, usize)>) -> Self {
        Self {
            id: id.to_string(),
            parts,
        }
    }
}

impl SeparationStage for PartitionStage {
    fn id(&self) -> &str {
        &self.id
    }

    fn produces(&self) -> Vec<StemCategory> {
        let mut out: Vec<StemCategory> = Vec::new();
        for (cat, _) in &self.parts {
            if !out.contains(cat) {
                out.push(*cat);
            }
        }
        out
    }

    fn requires(&self) -> Vec<String> {
        Vec::new()
    }

    fn run(&self, inputs: StageInputs<'_>) -> Result<Vec<Stem>, StageError> {
        let ch = usize::from(inputs.mix.channels);
        let frames = inputs.mix.frames();
        let n = self.parts.len();
        if n == 0 {
            return Err(StageError {
                stage: self.id.clone(),
                detail: "stage has no parts".to_string(),
            });
        }

        let mut out: Vec<Stem> = Vec::new();
        for category in self.produces() {
            let mut samples = vec![0.0f32; frames * ch];
            for f in 0..frames {
                let belongs = self
                    .parts
                    .iter()
                    .any(|(c, k)| *c == category && f % n == *k);
                if belongs {
                    for c in 0..ch {
                        samples[f * ch + c] = inputs.mix.samples[f * ch + c];
                    }
                }
            }
            out.push(Stem {
                category,
                samples,
                sample_rate: inputs.mix.sample_rate,
                channels: inputs.mix.channels,
            });
        }
        Ok(out)
    }
}

/// A stage consuming another stage's output (dependency demonstration
/// and the template for model chains).
pub struct DependentStage {
    /// Stage identifier.
    pub id: &'static str,
    /// Prerequisite stage ids.
    pub requires: Vec<String>,
    /// Categories produced (copies of the first available prerequisite
    /// stem, renamed).
    pub produces: Vec<StemCategory>,
}

impl SeparationStage for DependentStage {
    fn id(&self) -> &str {
        self.id
    }

    fn produces(&self) -> Vec<StemCategory> {
        self.produces.clone()
    }

    fn requires(&self) -> Vec<String> {
        self.requires.clone()
    }

    fn run(&self, inputs: StageInputs<'_>) -> Result<Vec<Stem>, StageError> {
        // First available prerequisite stem.
        let source = self
            .requires
            .iter()
            .find_map(|dep| inputs.prerequisites.get(dep))
            .and_then(|stems| stems.first());

        let frames = inputs.mix.frames();
        let ch = usize::from(inputs.mix.channels);
        Ok(self
            .produces
            .iter()
            .map(|category| Stem {
                category: *category,
                samples: match source {
                    Some(stem) => stem.samples.clone(),
                    None => vec![0.0; frames * ch],
                },
                sample_rate: inputs.mix.sample_rate,
                channels: inputs.mix.channels,
            })
            .collect())
    }
}
