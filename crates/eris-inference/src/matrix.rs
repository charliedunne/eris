//! Verified backend matrix: which model × backend combinations are
//! verified for quality (spec: compute-backends — GPU acceleration only
//! when the model and its quality are verified).

use serde::{Deserialize, Serialize};

use crate::backend::BackendKind;

/// One entry of the verification matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixEntry {
    /// Model identifier the verification applies to.
    pub model_id: String,
    /// Backend the verification applies to.
    pub backend: BackendKind,
    /// Whether the combination passed quality verification.
    pub verified: bool,
    /// Notes about the verification (method, tolerance, date).
    pub note: String,
}

/// The matrix of verified model × backend combinations.
///
/// CPU is implicitly always verified (baseline requirement); GPU
/// backends must be recorded and verified per model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedMatrix {
    entries: Vec<MatrixEntry>,
}

impl VerifiedMatrix {
    /// Records (or replaces) a verification entry.
    pub fn record(&mut self, entry: MatrixEntry) {
        self.entries
            .retain(|e| !(e.model_id == entry.model_id && e.backend == entry.backend));
        self.entries.push(entry);
    }

    /// Whether the given model × backend combination is verified.
    ///
    /// CPU is always verified (the baseline); GPU backends require an
    /// explicit verified entry.
    #[must_use]
    pub fn is_verified(&self, model_id: &str, backend: BackendKind) -> bool {
        if backend == BackendKind::Cpu {
            return true;
        }
        self.entries
            .iter()
            .any(|e| e.model_id == model_id && e.backend == backend && e.verified)
    }

    /// Returns all recorded entries.
    pub fn entries(&self) -> impl Iterator<Item = &MatrixEntry> {
        self.entries.iter()
    }
}
