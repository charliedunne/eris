//! Per-workspace settings and the editable color palette.
//!
//! Settings persist inside the workspace (`<root>/.eris/config/`), so a
//! workspace carries its own state (spec: `specs/workspace/spec.md`).

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::error::ErisError;
use crate::workspace::Workspace;

/// File name of the settings document inside the config directory.
const SETTINGS_FILE: &str = "settings.json";

/// The user-editable color palette (theme tokens).
///
/// Tokens are stored as hex color strings (e.g. `#rrggbb`). The default
/// palette ships with the application; the user may edit any token and
/// reset to defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPalette {
    tokens: BTreeMap<String, String>,
}

impl Default for ColorPalette {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl ColorPalette {
    /// Returns a palette populated with the shipped default tokens.
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut tokens = BTreeMap::new();
        tokens.insert("background".to_string(), "#101418".to_string());
        tokens.insert("surface".to_string(), "#1a2027".to_string());
        tokens.insert("text".to_string(), "#e8ecef".to_string());
        tokens.insert("text_muted".to_string(), "#9aa7b0".to_string());
        tokens.insert("accent".to_string(), "#4f9dff".to_string());
        tokens.insert("accent_secondary".to_string(), "#9d7cff".to_string());
        tokens.insert("success".to_string(), "#3fb96a".to_string());
        tokens.insert("warning".to_string(), "#e0a63f".to_string());
        tokens.insert("danger".to_string(), "#e05555".to_string());
        Self { tokens }
    }

    /// Returns the value of a palette token, if present.
    #[must_use]
    pub fn get(&self, token: &str) -> Option<&str> {
        self.tokens.get(token).map(String::as_str)
    }

    /// Sets (or overrides) a palette token.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] if the value is not a
    /// valid `#rrggbb` hex color.
    pub fn set(&mut self, token: &str, value: String) -> Result<(), ErisError> {
        if !is_hex_color(&value) {
            return Err(ErisError::IncompatibleFormat {
                detail: format!("'{value}' is not a valid #rrggbb color"),
            });
        }
        self.tokens.insert(token.to_string(), value);
        Ok(())
    }

    /// Restores the shipped default palette.
    pub fn reset(&mut self) {
        *self = Self::with_defaults();
    }

    /// Returns true when the palette has no tokens.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Iterates all tokens in alphabetical order (for editors/UIs).
    pub fn tokens(&self) -> impl Iterator<Item = (&str, &str)> {
        self.tokens.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// Returns true when the value is a valid `#rrggbb` hex color.
fn is_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// Per-workspace application settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Settings {
    /// The editable color palette.
    pub palette: ColorPalette,
}

impl Settings {
    /// Loads settings from the workspace config directory.
    ///
    /// Missing settings fall back to defaults (first run).
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when the settings file
    /// exists but cannot be parsed, or [`ErisError::PermissionDenied`]
    /// when it cannot be read.
    pub fn load(ws: &Workspace) -> Result<Self, ErisError> {
        let path = ws.config_dir().join(SETTINGS_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(&path).map_err(|_| ErisError::PermissionDenied {
            path: path.display().to_string(),
        })?;
        serde_json::from_str(&contents).map_err(|e| ErisError::IncompatibleFormat {
            detail: format!("settings file invalid: {e}"),
        })
    }

    /// Saves settings into the workspace config directory.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the file cannot be
    /// written inside the workspace.
    pub fn save(&self, ws: &Workspace) -> Result<(), ErisError> {
        let contents =
            serde_json::to_string_pretty(self).map_err(|e| ErisError::IncompatibleFormat {
                detail: format!("settings could not be serialized: {e}"),
            })?;
        let path = ws.config_dir().join(SETTINGS_FILE);
        fs::write(&path, contents).map_err(|_| ErisError::PermissionDenied {
            path: path.display().to_string(),
        })?;
        Ok(())
    }
}
