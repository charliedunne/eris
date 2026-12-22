//! Stem categories a separation model can produce.
//!
//! The category list mirrors the desired categories from the project
//! baseline; a category is only offered when a validated model declares
//! it (honest availability rule).

use serde::{Deserialize, Serialize};

/// A stem category that a separation model may produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemCategory {
    /// Vocals (general).
    Vocals,
    /// Lead/main vocal.
    LeadVocal,
    /// Backing vocals and second voices.
    BackingVocal,
    /// Vocal effects: reverb or vocal ambience.
    VocalEffects,
    /// Noise or artifacts.
    Noise,
    /// Full drum kit.
    FullDrums,
    /// Kick drum.
    Kick,
    /// Snare.
    Snare,
    /// Toms.
    Toms,
    /// Cymbals.
    Cymbals,
    /// Bass.
    Bass,
    /// Guitar (general).
    Guitar,
    /// Acoustic guitar.
    AcousticGuitar,
    /// Electric guitar.
    ElectricGuitar,
    /// Piano and keyboards.
    Piano,
    /// Other instruments separable by real, verifiable models.
    OtherInstrument,
    /// The complement stem ("everything not selected"). Pipeline-
    /// generated, never declared by a model (hence not in `ALL`).
    Other,
}

impl StemCategory {
    /// All model-declared categories in display order.
    ///
    /// `Other` (the pipeline-generated complement) is intentionally
    /// excluded: it is never declared by a model and is managed by the
    /// separation pipeline.
    pub const ALL: &'static [StemCategory] = &[
        StemCategory::Vocals,
        StemCategory::LeadVocal,
        StemCategory::BackingVocal,
        StemCategory::VocalEffects,
        StemCategory::Noise,
        StemCategory::FullDrums,
        StemCategory::Kick,
        StemCategory::Snare,
        StemCategory::Toms,
        StemCategory::Cymbals,
        StemCategory::Bass,
        StemCategory::Guitar,
        StemCategory::AcousticGuitar,
        StemCategory::ElectricGuitar,
        StemCategory::Piano,
        StemCategory::OtherInstrument,
    ];

    /// Returns the stable snake_case identifier of the category.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            StemCategory::Vocals => "vocals",
            StemCategory::LeadVocal => "lead_vocal",
            StemCategory::BackingVocal => "backing_vocal",
            StemCategory::VocalEffects => "vocal_effects",
            StemCategory::Noise => "noise",
            StemCategory::FullDrums => "full_drums",
            StemCategory::Kick => "kick",
            StemCategory::Snare => "snare",
            StemCategory::Toms => "toms",
            StemCategory::Cymbals => "cymbals",
            StemCategory::Bass => "bass",
            StemCategory::Guitar => "guitar",
            StemCategory::AcousticGuitar => "acoustic_guitar",
            StemCategory::ElectricGuitar => "electric_guitar",
            StemCategory::Piano => "piano",
            StemCategory::OtherInstrument => "other_instrument",
            StemCategory::Other => "other",
        }
    }
}

impl std::fmt::Display for StemCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
