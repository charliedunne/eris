//! Core primitives for eris.
//!
//! This crate holds the single source of truth for the project name, the
//! workspace model with strict data containment, the typed error
//! taxonomy, and per-workspace settings.

pub mod error;
pub mod logging;
pub mod settings;
pub mod workspace;

/// Single source of truth for the project name.
///
/// Renaming the project only requires changing this constant: every crate
/// resolves the application name through it (no duplicated literals).
pub const PROJECT_NAME: &str = "eris";

/// Returns the application name.
///
/// @return The application name, resolved through [`PROJECT_NAME`].
pub fn app_name() -> &'static str {
    PROJECT_NAME
}

#[cfg(test)]
mod tests {
    use super::{PROJECT_NAME, app_name};

    /// The application name must always resolve through the single
    /// project-name constant.
    #[test]
    fn app_name_matches_project_name_constant() {
        assert_eq!(app_name(), PROJECT_NAME);
    }
}
