//! License classification and suitability gating for AI models.
//!
//! Policy (project baseline): eris is an open-source tool for private,
//! non-commercial use. Permissive licenses are always usable;
//! non-commercial licenses require explicit user acceptance; unknown or
//! restrictive terms are blocked (fail-closed). The code license and the
//! weights license are always evaluated separately — a permissive
//! repository license never implies usable weights.

use crate::registry::ModelRecord;

/// Suitability tier of a model's weights license.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseTier {
    /// Permissive (MIT, Apache, BSD, CC-BY, CC0, ...).
    Permissive,
    /// Non-commercial terms: allowed only with explicit user acceptance.
    NonCommercial,
    /// Research/scientific-purposes-only terms: blocked.
    Restrictive,
    /// Unknown or unstated terms: blocked (fail-closed).
    Unknown,
}

/// Classifies a weights-license terms string into a [`LicenseTier`].
///
/// # Arguments
///
/// * `terms` — the license terms text stated for the weights (may be empty).
///
/// @return The classified tier.
#[must_use]
pub fn classify_weights_license(terms: &str) -> LicenseTier {
    let lower = terms.to_lowercase();
    let trimmed = lower.trim();
    if trimmed.is_empty() {
        return LicenseTier::Unknown;
    }

    // Non-commercial markers (checked first: CC-BY-NC-* contains "nc").
    let has_nc_word = trimmed
        .split(|c: char| !c.is_alphanumeric())
        .any(|token| token == "nc");
    if has_nc_word || trimmed.contains("non-commercial") || trimmed.contains("noncommercial") {
        return LicenseTier::NonCommercial;
    }

    // Research/scientific-only grants.
    if trimmed.contains("research")
        || trimmed.contains("scientific")
        || trimmed.contains("educational")
        || trimmed.contains("academic")
    {
        return LicenseTier::Restrictive;
    }

    // Explicitly restrictive statements.
    if trimmed.contains("all rights reserved") {
        return LicenseTier::Unknown;
    }

    // Permissive licenses.
    const PERMISSIVE: &[&str] = &[
        "mit",
        "apache",
        "bsd",
        "cc-by",
        "cc0",
        "cc-0",
        "isc",
        "zlib",
        "mpl",
        "0bsd",
        "unlicense",
        "wtfpl",
    ];
    if PERMISSIVE.iter().any(|p| trimmed.contains(p)) {
        return LicenseTier::Permissive;
    }

    LicenseTier::Unknown
}

/// Evaluates whether a model may be used, given its weights license and
/// whether the user explicitly accepted non-commercial terms.
///
/// # Errors
///
/// Returns an explanatory string when the model may not be used.
pub fn license_status(record: &ModelRecord, accept_non_commercial: bool) -> Result<(), String> {
    match classify_weights_license(&record.weights_license) {
        LicenseTier::Permissive => Ok(()),
        LicenseTier::NonCommercial => {
            if accept_non_commercial {
                Ok(())
            } else {
                Err(format!(
                    "model '{}' carries non-commercial license terms ({}); explicit acceptance is required for private use",
                    record.id, record.weights_license
                ))
            }
        }
        LicenseTier::Restrictive => Err(format!(
            "model '{}' carries restrictive terms ({}): research/scientific use only, not permitted",
            record.id, record.weights_license
        )),
        LicenseTier::Unknown => Err(format!(
            "model '{}' has unknown or unstated weights license terms; fail-closed, it cannot be used",
            record.id
        )),
    }
}
