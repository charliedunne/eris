//! Model adapters: the interface every model implements, plus the
//! baseline adapter set (design D5) with honest license metadata.
//!
//! The adapter interface is the late-connection point required by the
//! fail-closed rule: a blocked category can be unblocked later by
//! registering a compliant model without redesign.

use eris_models::category::StemCategory;
use eris_models::registry::ModelRecord;

/// What a model produces: stem categories and/or transcription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterOutputs {
    /// Stem categories the model can produce (empty for transcription
    /// models).
    pub stem_categories: &'static [StemCategory],
    /// Whether the model performs audio-to-MIDI transcription.
    pub transcription: bool,
}

/// Static metadata describing one baseline model (provenance from
/// primary-source research, 2026-12-21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterMetadata {
    /// Unique model identifier.
    pub model_id: &'static str,
    /// Human-readable name.
    pub name: &'static str,
    /// Official source URL.
    pub origin: &'static str,
    /// Model version (pinned at install time; see design open
    /// questions).
    pub version: &'static str,
    /// License of the code.
    pub code_license: &'static str,
    /// License of the weights (separate field — never inferred from the
    /// repository license).
    pub weights_license: &'static str,
    /// Author(s).
    pub author: &'static str,
    /// Honest caveats about licensing or quality (recorded in the
    /// registry and surfaced in the UI/reports).
    pub license_caveat: &'static str,
    /// Model-native sample rate in Hz.
    pub sample_rate: u32,
    /// Model-native chunk length in samples.
    pub chunk_samples: usize,
    /// What the model produces.
    pub outputs: AdapterOutputs,
}

/// The baseline adapter set (design D5).
///
/// License honesty notes:
/// - SCNet's checkpoint derives from MUSDB18-HQ (research/educational
///   dataset) with unsettled checkpoint terms: recorded honestly and
///   gated (fail-closed) until clarified — the architecture keeps the
///   slot ready for a compliant checkpoint.
/// - Kong piano weights are CC-BY-4.0 but were trained on MAESTRO v2
///   (CC BY-NC-SA): caveat recorded.
pub const BASELINE_ADAPTERS: &[AdapterMetadata] = &[
    AdapterMetadata {
        model_id: "scnet-int8",
        name: "SCNet (int8, 4-stem)",
        origin: "https://github.com/starrytong/SCNet",
        version: "base-int8",
        code_license: "MIT",
        weights_license: "MUSDB18-HQ derived checkpoint; terms unsettled (research/educational dataset)",
        author: "Weinan Tong et al.",
        license_caveat: "Trained on MUSDB18-HQ (research/educational license); checkpoint terms unsettled — gated until clarified (fail-closed).",
        sample_rate: 44100,
        chunk_samples: 44100 * 4, // assumed; verify against the model card at wiring time
        outputs: AdapterOutputs {
            stem_categories: &[
                StemCategory::Vocals,
                StemCategory::FullDrums,
                StemCategory::Bass,
            ],
            transcription: false,
        },
    },
    AdapterMetadata {
        model_id: "melbandroformer-vocals",
        name: "Mel-Band RoFormer (vocals)",
        origin: "https://huggingface.co/KimberleyJSN/melbandroformer",
        version: "1.0",
        code_license: "MIT",
        weights_license: "MIT",
        author: "KimberleyJSN (Kimberley Jensen)",
        license_caveat: "",
        sample_rate: 44100,
        chunk_samples: 44100 * 4, // assumed; verify against the model card at wiring time
        outputs: AdapterOutputs {
            stem_categories: &[StemCategory::Vocals],
            transcription: false,
        },
    },
    AdapterMetadata {
        model_id: "basic-pitch",
        name: "Spotify Basic Pitch (transcription)",
        origin: "https://github.com/spotify/basic-pitch",
        version: "nmp.onnx",
        code_license: "Apache-2.0",
        weights_license: "Apache-2.0",
        author: "Spotify (Bittner et al.)",
        license_caveat: "Training data terms not described upstream (recorded).",
        sample_rate: 44100,
        chunk_samples: 43844, // verified from the model graph: input [N, 43844, 1]
        outputs: AdapterOutputs {
            stem_categories: &[],
            transcription: true,
        },
    },
    AdapterMetadata {
        model_id: "kong-piano",
        name: "Kong piano CRNN (transcription)",
        origin: "https://github.com/qiuqiangkong/piano_transcription_inference",
        version: "1.0",
        code_license: "MIT",
        weights_license: "CC-BY-4.0",
        author: "Qiuqiang Kong et al. (ByteDance)",
        license_caveat: "Checkpoint CC-BY-4.0 (Zenodo) but trained on MAESTRO v2 (CC BY-NC-SA); training-data terms ambiguity recorded.",
        sample_rate: 44100,
        chunk_samples: 44100 * 2, // assumed; verify against the model card at wiring time
        outputs: AdapterOutputs {
            stem_categories: &[],
            transcription: true,
        },
    },
];

/// Returns the baseline adapter metadata set.
#[must_use]
pub fn baseline_adapters() -> &'static [AdapterMetadata] {
    BASELINE_ADAPTERS
}

/// Builds a registry [`ModelRecord`] from adapter metadata.
///
/// Used by the explicit install flow: when the user installs a baseline
/// model, its provenance record is generated from this metadata plus the
/// verified hash and file name.
#[must_use]
pub fn record_from_metadata(
    meta: &AdapterMetadata,
    sha256: String,
    filename: String,
) -> ModelRecord {
    ModelRecord {
        id: meta.model_id.to_string(),
        name: meta.name.to_string(),
        origin: meta.origin.to_string(),
        version: meta.version.to_string(),
        code_license: meta.code_license.to_string(),
        weights_license: meta.weights_license.to_string(),
        author: meta.author.to_string(),
        capabilities: meta.outputs.stem_categories.to_vec(),
        sha256,
        filename,
    }
}
