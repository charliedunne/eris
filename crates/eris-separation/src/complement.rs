//! Complement ("Other") logic: category hierarchy, selection
//! de-duplication, residual computation, and real-substance checks.
//!
//! Rules (spec: stem-separation):
//! - `Other` contains everything that was not selected.
//! - `Other` is never an artificially created silent file: when no
//!   substantial residual remains, no `Other` is generated.
//! - Parent + child selections are not double-counted: a child stem
//!   whose parent is also selected is excluded from the complement
//!   computation (the child is exported, but its material is already
//!   inside the parent).

use eris_models::category::StemCategory;

use crate::stage::{Mix, Stem};

/// Residual energies below this maximum-abs threshold count as "no real
/// residual" (float noise level; documented epsilon, tunable).
pub const RESIDUAL_EPSILON: f32 = 1e-6;

/// Returns the parent category of a sub-stem, if any (hierarchy for
/// de-duplication).
#[must_use]
pub fn parent_of(category: StemCategory) -> Option<StemCategory> {
    match category {
        StemCategory::Kick | StemCategory::Snare | StemCategory::Toms | StemCategory::Cymbals => {
            Some(StemCategory::FullDrums)
        }
        StemCategory::LeadVocal | StemCategory::BackingVocal => Some(StemCategory::Vocals),
        _ => None,
    }
}

/// Removes child categories whose parent is also selected (no material
/// double-counting in the complement).
#[must_use]
pub fn dedupe_selection(selection: &[StemCategory]) -> Vec<StemCategory> {
    selection
        .iter()
        .copied()
        .filter(|cat| match parent_of(*cat) {
            Some(parent) => !selection.contains(&parent),
            None => true,
        })
        .collect()
}

/// Computes the residual: `mix` minus the sum of `stems`, sample-
/// aligned. Stems shorter than the mix contribute nothing beyond their
/// end; stems longer are truncated. Format mismatches contribute zero
/// (honest: no data invented).
#[must_use]
pub fn residual(mix: &Mix, stems: &[&Stem]) -> Vec<f32> {
    let ch = usize::from(mix.channels);
    let frames = mix.frames();
    let mut out = mix.samples.clone();

    for stem in stems {
        if stem.channels != mix.channels || stem.sample_rate != mix.sample_rate {
            continue;
        }
        let sframes = stem.frames();
        for f in 0..frames.min(sframes) {
            for c in 0..ch {
                out[f * ch + c] -= stem.samples[f * ch + c];
            }
        }
    }
    out
}

/// True when the samples contain real material above the epsilon (max
/// absolute value). Used to decide whether `Other` should exist.
#[must_use]
pub fn has_real_substance(samples: &[f32], epsilon: f32) -> bool {
    samples.iter().any(|&s| s.abs() > epsilon)
}
