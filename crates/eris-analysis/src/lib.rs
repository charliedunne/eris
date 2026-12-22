//! Local DSP music analysis for eris: beats, tempo, meter, key,
//! chords, song structure, and modulations — baseline-grade, computed
//! fully locally, with honest estimation labels (spec: music-analysis).
//!
//! Note: the analysis is pure Rust DSP (no external model or C
//! dependency). Every attribute is an estimate; methods and limitations
//! are recorded in [`AnalysisResult::report_notes`] for the run report.

pub mod analysis;
pub mod dsp;

pub use analysis::{
    AnalysisResult, ChordQuality, ChordSegment, KeyEstimate, MeterEstimate, Mode, Modulation,
    Section, SectionLabel, analyze,
};

/// Returns the application name, resolved through the single
/// project-name constant defined in `eris-core`.
///
/// @return The application name.
pub fn app_name() -> &'static str {
    eris_core::PROJECT_NAME
}

#[cfg(test)]
mod tests {
    /// The application name must resolve through the single
    /// project-name constant (no duplicated literals).
    #[test]
    fn app_name_resolves_through_core_constant() {
        assert_eq!(crate::app_name(), eris_core::PROJECT_NAME);
    }
}
