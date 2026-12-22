//! Workspace model: the user-selected working folder that scopes every
//! operation of the application, with strict data containment.
//!
//! Nothing is ever written outside the workspace root (spec:
//! `specs/workspace/spec.md`).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::ErisError;

/// Name of the state directory created inside every workspace.
const ERIS_DIR: &str = ".eris";

/// A user-selected working folder that scopes all application activity.
///
/// All state (settings, models, caches, logs, temporary files) lives
/// inside `<root>/.eris/`; no write ever escapes the root.
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    /// Opens (or initializes) the workspace at the given folder.
    ///
    /// The folder must exist, be a directory, and be writable; the `.eris`
    /// state layout is created if missing.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] if the path is not a usable
    /// writable directory, or if the state layout cannot be created.
    pub fn open(root: &Path) -> Result<Self, ErisError> {
        let meta = fs::metadata(root).map_err(|_| ErisError::PermissionDenied {
            path: root.display().to_string(),
        })?;
        if !meta.is_dir() {
            return Err(ErisError::PermissionDenied {
                path: root.display().to_string(),
            });
        }

        let ws = Self {
            root: root.to_path_buf(),
        };
        for dir in [
            ws.eris_dir(),
            ws.config_dir(),
            ws.logs_dir(),
            ws.models_dir(),
            ws.cache_dir(),
            ws.tmp_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|_| ErisError::PermissionDenied {
                path: dir.display().to_string(),
            })?;
        }
        Ok(ws)
    }

    /// Returns the workspace root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns `<root>/.eris` (the state directory).
    #[must_use]
    pub fn eris_dir(&self) -> PathBuf {
        self.root.join(ERIS_DIR)
    }

    /// Returns `<root>/.eris/config` (settings, palette).
    #[must_use]
    pub fn config_dir(&self) -> PathBuf {
        self.eris_dir().join("config")
    }

    /// Returns `<root>/.eris/logs` (rotating logs, per-user subfolder).
    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.eris_dir().join("logs")
    }

    /// Returns `<root>/.eris/models` (installed AI models).
    #[must_use]
    pub fn models_dir(&self) -> PathBuf {
        self.eris_dir().join("models")
    }

    /// Returns `<root>/.eris/cache` (caches).
    #[must_use]
    pub fn cache_dir(&self) -> PathBuf {
        self.eris_dir().join("cache")
    }

    /// Returns `<root>/.eris/tmp` (temporary/segment files).
    #[must_use]
    pub fn tmp_dir(&self) -> PathBuf {
        self.eris_dir().join("tmp")
    }

    /// Resolves a relative path so that it is guaranteed to stay inside
    /// the workspace (lexical containment guard).
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the resolved path
    /// would escape the workspace root (e.g. via `..` traversal).
    pub fn resolve_inside(&self, candidate: &Path) -> Result<PathBuf, ErisError> {
        let mut resolved = self.root.clone();
        for component in candidate.components() {
            match component {
                Component::ParentDir => {
                    // Traversal beyond the root: reject.
                    return Err(ErisError::PermissionDenied {
                        path: candidate.display().to_string(),
                    });
                }
                Component::RootDir | Component::Prefix(_) | Component::CurDir => {
                    // Absolute or current-dir components cannot be honored
                    // inside the workspace.
                    return Err(ErisError::PermissionDenied {
                        path: candidate.display().to_string(),
                    });
                }
                Component::Normal(part) => resolved.push(part),
            }
        }
        Ok(resolved)
    }

    /// Writes a file inside the workspace at the given relative path,
    /// creating parent directories as needed.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] if the target resolves
    /// outside the workspace, or an I/O failure maps to
    /// [`ErisError::PermissionDenied`].
    pub fn write_file(&self, rel: &Path, contents: &[u8]) -> Result<PathBuf, ErisError> {
        let target = self.resolve_inside(rel)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|_| ErisError::PermissionDenied {
                path: parent.display().to_string(),
            })?;
        }
        fs::write(&target, contents).map_err(|_| ErisError::PermissionDenied {
            path: target.display().to_string(),
        })?;
        Ok(target)
    }
}
