//! Model registry: provenance metadata, validation, and capability
//! availability for installed AI models.
//!
//! The registry is stored inside the workspace
//! (`<workspace>/.eris/models/registry.json`).

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::category::StemCategory;
use crate::license::license_status;

/// File name of the registry document inside the models directory.
const REGISTRY_FILE: &str = "registry.json";

/// Provenance and capability record for one AI model.
///
/// Code license and weights license are stored as separate fields: a
/// permissive repository license never implies usable weights.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRecord {
    /// Unique identifier of the model.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Source URL (official repository / model card).
    pub origin: String,
    /// Model version.
    pub version: String,
    /// License of the code (separate field).
    pub code_license: String,
    /// License of the weights (separate field).
    pub weights_license: String,
    /// Author(s) of the model.
    pub author: String,
    /// Stem categories the model can produce.
    pub capabilities: Vec<StemCategory>,
    /// SHA-256 hash (lowercase hex) of the weights file.
    pub sha256: String,
    /// File name of the weights file inside the models directory
    /// (simple name, no path separators).
    pub filename: String,
}

/// Availability of a stem category, derived from registered models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    /// The category can be produced by at least one validated model.
    Enabled {
        /// Ids of the models that provide the category.
        models: Vec<String>,
    },
    /// The category is disabled; `reason` explains why (honest
    /// availability rule).
    Disabled {
        /// Explanation shown to the user.
        reason: String,
    },
}

/// Validates the structural completeness of a [`ModelRecord`].
///
/// # Errors
///
/// Returns [`ErisError::IncompatibleFormat`] when provenance fields are
/// missing or the recorded hash/filename is malformed.
pub fn validate_record(record: &ModelRecord) -> Result<(), ErisError> {
    // weights_license is intentionally NOT required to be non-empty: a
    // model record with unstated terms is recorded as such and blocked by
    // license gating (fail-closed), which is more honest than refusing
    // to register the model at all.
    let required: [(&str, &str); 6] = [
        ("id", &record.id),
        ("name", &record.name),
        ("origin", &record.origin),
        ("version", &record.version),
        ("code_license", &record.code_license),
        ("author", &record.author),
    ];
    for (field, value) in required {
        if value.trim().is_empty() {
            return Err(ErisError::IncompatibleFormat {
                detail: format!("model metadata incomplete: missing '{field}'"),
            });
        }
    }

    if record.sha256.len() != 64 || !record.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ErisError::IncompatibleFormat {
            detail: "recorded SHA-256 hash is malformed (expected 64 hex characters)".to_string(),
        });
    }

    if record.filename.is_empty()
        || record.filename.contains('/')
        || record.filename.contains('\\')
        || record.filename == "."
        || record.filename == ".."
    {
        return Err(ErisError::IncompatibleFormat {
            detail: "model filename must be a simple name without path separators".to_string(),
        });
    }

    Ok(())
}

/// The model registry stored inside the workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelRegistry {
    records: BTreeMap<String, ModelRecord>,
}

impl ModelRegistry {
    /// Loads the registry from the workspace; an absent registry is
    /// treated as empty.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the registry file
    /// cannot be read, or [`ErisError::IncompatibleFormat`] when it is
    /// corrupt.
    pub fn load(ws: &Workspace) -> Result<Self, ErisError> {
        let path = ws.models_dir().join(REGISTRY_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(&path).map_err(|_| ErisError::PermissionDenied {
            path: path.display().to_string(),
        })?;
        serde_json::from_str(&contents).map_err(|e| ErisError::IncompatibleFormat {
            detail: format!("model registry invalid: {e}"),
        })
    }

    /// Saves the registry into the workspace.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the file cannot be
    /// written inside the workspace.
    pub fn save(&self, ws: &Workspace) -> Result<(), ErisError> {
        let contents =
            serde_json::to_string_pretty(self).map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("registry could not be serialized: {e}"),
            })?;
        let path = ws.models_dir().join(REGISTRY_FILE);
        fs::write(&path, contents).map_err(|_| ErisError::PermissionDenied {
            path: path.display().to_string(),
        })?;
        Ok(())
    }

    /// Registers a model record after structural validation.
    ///
    /// # Errors
    ///
    /// Propagates [`validate_record`] failures.
    pub fn register(&mut self, record: &ModelRecord) -> Result<(), ErisError> {
        validate_record(record)?;
        self.records.insert(record.id.clone(), record.clone());
        Ok(())
    }

    /// Returns the record with the given id, if present.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ModelRecord> {
        self.records.get(id)
    }

    /// Returns true when a record with the given id exists.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.records.contains_key(id)
    }

    /// Removes and returns the record with the given id.
    pub fn remove(&mut self, id: &str) -> Option<ModelRecord> {
        self.records.remove(id)
    }

    /// Returns all records.
    pub fn all(&self) -> impl Iterator<Item = &ModelRecord> {
        self.records.values()
    }

    /// Computes the availability of a stem category from the registered
    /// models (honest availability rule).
    ///
    /// A model counts toward availability when its weights license is
    /// permissive or non-commercial (acceptance is requested at
    /// install/use time); unknown or restrictive terms never enable a
    /// category.
    #[must_use]
    pub fn availability(&self, category: StemCategory) -> Availability {
        let mut providers = Vec::new();
        let mut declared_any = false;
        for record in self.records.values() {
            if !record.capabilities.contains(&category) {
                continue;
            }
            declared_any = true;
            // NC acceptance is deferred to install/use time; availability
            // only requires the license to be potentially usable.
            if license_status(record, true).is_ok() {
                providers.push(record.id.clone());
            }
        }

        if !providers.is_empty() {
            return Availability::Enabled { models: providers };
        }

        let reason = if declared_any {
            format!(
                "Models for '{}' exist but none passed license validation (unknown or restrictive weights terms).",
                category
            )
        } else {
            format!(
                "No model declares the '{}' capability. Install a model that provides it.",
                category
            )
        };
        Availability::Disabled { reason }
    }
}
