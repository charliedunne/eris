//! Verification tests for the model adapter interface and the baseline
//! adapter set (spec: model-management — capability metadata; design D5).

use eris_inference::adapter::{
    AdapterMetadata, AdapterOutputs, baseline_adapters, record_from_metadata,
};
use eris_models::category::StemCategory;
use eris_models::registry::validate_record;

/// Every baseline adapter must declare complete metadata (provenance).
#[test]
fn baseline_metadata_is_complete() {
    for meta in baseline_adapters() {
        assert!(!meta.model_id.is_empty(), "missing id");
        assert!(!meta.name.is_empty(), "missing name: {}", meta.model_id);
        assert!(
            meta.origin.starts_with("https://"),
            "missing origin URL: {}",
            meta.model_id
        );
        assert!(!meta.author.is_empty(), "missing author: {}", meta.model_id);
        assert!(
            !meta.code_license.is_empty(),
            "missing code license: {}",
            meta.model_id
        );
        assert!(
            !meta.weights_license.is_empty(),
            "missing weights license: {}",
            meta.model_id
        );
        assert!(meta.sample_rate > 0, "bad sample rate: {}", meta.model_id);
        assert!(meta.chunk_samples > 0, "bad chunk size: {}", meta.model_id);
    }
}

/// Baseline adapter set matches the researched model list (design D5).
#[test]
fn baseline_set_matches_research() {
    let adapters = baseline_adapters();
    let ids: Vec<&str> = adapters.iter().map(|m| m.model_id).collect();
    assert_eq!(ids.len(), 4, "expected the 4 baseline models");
    for expected in [
        "scnet-int8",
        "melbandroformer-vocals",
        "basic-pitch",
        "kong-piano",
    ] {
        assert!(ids.contains(&expected), "missing baseline model {expected}");
    }
}

/// Capabilities match the research findings (honest availability).
#[test]
fn capabilities_match_research() {
    let adapters = baseline_adapters();

    let scnet = adapters
        .iter()
        .find(|m| m.model_id == "scnet-int8")
        .unwrap();
    for cat in [
        StemCategory::Vocals,
        StemCategory::FullDrums,
        StemCategory::Bass,
    ] {
        assert!(
            scnet.outputs.stem_categories.contains(&cat),
            "SCNet must declare {cat}"
        );
    }

    let mbr = adapters
        .iter()
        .find(|m| m.model_id == "melbandroformer-vocals")
        .unwrap();
    assert_eq!(mbr.outputs.stem_categories, &[StemCategory::Vocals]);
    assert!(!mbr.outputs.transcription);

    // Transcription models produce no stems.
    for id in ["basic-pitch", "kong-piano"] {
        let m = adapters.iter().find(|x| x.model_id == id).unwrap();
        assert!(
            m.outputs.transcription,
            "{id} must be a transcription model"
        );
        assert!(
            m.outputs.stem_categories.is_empty(),
            "{id} must not declare stem categories"
        );
    }
}

/// License caveats from the research are recorded honestly.
#[test]
fn license_caveats_recorded() {
    let adapters = baseline_adapters();

    let scnet = adapters
        .iter()
        .find(|m| m.model_id == "scnet-int8")
        .unwrap();
    assert!(
        scnet.license_caveat.to_lowercase().contains("musdb"),
        "SCNet caveat must mention the MUSDB checkpoint ambiguity"
    );

    let kong = adapters
        .iter()
        .find(|m| m.model_id == "kong-piano")
        .unwrap();
    assert!(
        kong.license_caveat.to_lowercase().contains("maestro"),
        "Kong piano caveat must mention the MAESTRO training-data issue"
    );

    let mbr = adapters
        .iter()
        .find(|m| m.model_id == "melbandroformer-vocals")
        .unwrap();
    assert_eq!(mbr.weights_license, "MIT");

    let bp = adapters
        .iter()
        .find(|m| m.model_id == "basic-pitch")
        .unwrap();
    assert!(bp.weights_license.to_lowercase().contains("apache"));
}

/// Records built from adapter metadata pass registry validation
/// (provenance complete), so the explicit install flow can register them.
#[test]
fn metadata_converts_to_valid_registry_records() {
    for meta in baseline_adapters() {
        let record = record_from_metadata(meta, "a".repeat(64), format!("{}.onnx", meta.model_id));
        assert!(
            validate_record(&record).is_ok(),
            "record for {} must be valid",
            meta.model_id
        );
        assert_eq!(record.id, meta.model_id);
        assert_eq!(record.capabilities, meta.outputs.stem_categories.to_vec());
    }
}

/// AdapterOutputs sanity: an outputs struct with stems and transcription.
#[test]
fn outputs_struct_shape() {
    let outputs = AdapterOutputs {
        stem_categories: &[StemCategory::Piano],
        transcription: false,
    };
    assert_eq!(outputs.stem_categories.len(), 1);
    assert!(!outputs.transcription);
}
