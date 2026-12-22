//! Explicit model installation, removal, and update flows.
//!
//! Installation never fetches from the network: the caller provides the
//! downloaded contents. Every install verifies the SHA-256 hash against
//! the recorded provenance, enforces license gating, and writes only
//! inside the workspace (containment rule).

use std::fs;
use std::path::Path;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::license::license_status;
use crate::registry::{ModelRecord, ModelRegistry, validate_record};

/// Computes the workspace-relative path of a model file.
///
/// File names are validated to be simple names (no path separators) at
/// registration time, and every consumer re-resolves the path through
/// [`Workspace::resolve_inside`] before touching the disk.
///
/// @param filename The validated simple file name.
/// @return The workspace-relative path under `.eris/models`.
fn model_rel_path(filename: &str) -> std::path::PathBuf {
    Path::new(".eris/models").join(filename)
}

/// A request to install one model.
pub struct InstallRequest<'a> {
    /// Provenance record (including the expected SHA-256 of the weights).
    pub record: ModelRecord,
    /// The downloaded model contents (fetched by the caller).
    pub contents: &'a [u8],
    /// Explicit user acceptance of non-commercial license terms.
    pub accept_non_commercial: bool,
}

/// Verifies whether an installed model is usable right now (fail-closed
/// runtime validation): license gating plus hash consistency of the file
/// on disk.
///
/// # Errors
///
/// Returns an explanatory string when the model must not be used.
pub fn is_usable(
    ws: &Workspace,
    record: &ModelRecord,
    accept_non_commercial: bool,
) -> Result<(), String> {
    license_status(record, accept_non_commercial)?;

    let path = model_rel_path(&record.filename);
    let resolved = ws
        .resolve_inside(&path)
        .map_err(|_| "model file path escaped the workspace".to_string())?;
    if !resolved.exists() {
        return Err(format!(
            "model '{}' file is missing from the workspace",
            record.id
        ));
    }
    let contents =
        fs::read(&resolved).map_err(|_| format!("model '{}' file cannot be read", record.id))?;
    let actual = crate::sha256_hex(&contents);
    if actual != record.sha256 {
        return Err(format!(
            "model '{}' failed hash verification (file altered or corrupted)",
            record.id
        ));
    }
    Ok(())
}

/// Installs a model: validates provenance and license, verifies the
/// SHA-256 hash, writes the file inside the workspace, and registers it.
///
/// # Errors
///
/// - [`ErisError::IncompatibleFormat`]: incomplete provenance or license
///   gating failure (with explanation).
/// - [`ErisError::IncorrectHash`]: contents do not match the recorded
///   SHA-256 hash.
/// - [`ErisError::PermissionDenied`]: workspace write failure.
pub fn install_model(ws: &Workspace, req: &InstallRequest<'_>) -> Result<(), ErisError> {
    validate_record(&req.record)?;

    license_status(&req.record, req.accept_non_commercial).map_err(|explanation| {
        ErisError::IncompatibleFormat {
            detail: format!(
                "model '{}' cannot be installed: {explanation}",
                req.record.id
            ),
        }
    })?;

    let actual = crate::sha256_hex(req.contents);
    if actual != req.record.sha256 {
        return Err(ErisError::IncorrectHash {
            model: req.record.id.clone(),
        });
    }

    let rel = model_rel_path(&req.record.filename);
    ws.write_file(&rel, req.contents)?;

    let mut registry = ModelRegistry::load(ws)?;
    registry.register(&req.record)?;
    registry.save(ws)?;
    Ok(())
}

/// Removes an installed model: deletes its file and registry entry.
///
/// # Errors
///
/// Returns [`ErisError::ModelAbsent`] when the model is not registered.
pub fn remove_model(ws: &Workspace, id: &str) -> Result<(), ErisError> {
    let mut registry = ModelRegistry::load(ws)?;
    let record = registry.remove(id).ok_or_else(|| ErisError::ModelAbsent {
        model: id.to_string(),
    })?;

    let rel = model_rel_path(&record.filename);
    if let Ok(path) = ws.resolve_inside(&rel) {
        let _ = fs::remove_file(path); // ignore missing file
    }

    registry.save(ws)?;
    Ok(())
}

/// Updates an installed model's weights: re-verifies the hash of the new
/// contents before replacing the file and the registry entry.
///
/// # Errors
///
/// - [`ErisError::ModelAbsent`]: the model is not registered.
/// - [`ErisError::IncorrectHash`]: new contents do not match the
///   expected hash; the installed file is left untouched.
/// - [`ErisError::PermissionDenied`]: workspace write failure.
pub fn update_model(
    ws: &Workspace,
    id: &str,
    contents: &[u8],
    expected_sha256: &str,
) -> Result<(), ErisError> {
    let mut registry = ModelRegistry::load(ws)?;
    let mut record = registry
        .get(id)
        .cloned()
        .ok_or_else(|| ErisError::ModelAbsent {
            model: id.to_string(),
        })?;

    let actual = crate::sha256_hex(contents);
    if actual != expected_sha256 {
        return Err(ErisError::IncorrectHash {
            model: id.to_string(),
        });
    }

    let rel = model_rel_path(&record.filename);
    ws.write_file(&rel, contents)?;

    record.sha256 = expected_sha256.to_string();
    registry.remove(id);
    registry.register(&record)?;
    registry.save(ws)?;
    Ok(())
}
