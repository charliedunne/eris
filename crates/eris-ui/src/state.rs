//! Headless-testable UI state machine: the workflow screens, category
//! availability (honest disabled + explained), progress/cancellation,
//! the player/mixer state, the editable palette, and the distinct error
//! surfaces for all ten error classes (spec: app-ui).
//!
//! The Slint layer (`ui/app.slint`) binds to this state; the state
//! itself is pure Rust and fully testable without a window.

use std::path::{Path, PathBuf};

use eris_core::error::ErisError;
use eris_core::settings::{ColorPalette, Settings};
use eris_core::workspace::Workspace;
use eris_models::category::StemCategory;
use eris_models::registry::{Availability, ModelRegistry};

/// Workflow screens, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Workspace selection (first step for a new user).
    WorkspaceSelect,
    /// Input provision (file or link).
    Ingest,
    /// Detected-track (category) selection.
    TrackSelect,
    /// START with progress + cancel.
    Running,
    /// Player/mixer with per-track options.
    Player,
    /// Settings (palette editor, about).
    Settings,
}

/// One category row in the track-selection screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRow {
    /// The musical category (never an internal model id).
    pub category: StemCategory,
    /// Whether at least one validated model provides it.
    pub enabled: bool,
    /// Explanation: why disabled, or which models provide it (spec:
    /// disabled options explained).
    pub explanation: String,
    /// User selection.
    pub selected: bool,
}

/// Live progress view (percentage + ETA + note).
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressView {
    /// Progress in [0, 100].
    pub percent: f32,
    /// Estimated seconds remaining, when known.
    pub eta_seconds: Option<f32>,
    /// Current stage note.
    pub note: String,
}

/// Identifier of a per-track menu option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackAction {
    /// Export to audio (format choice).
    ExportAudio,
    /// Export to MIDI (gated on a verified transcription model).
    ExportMidi,
    /// Musical analysis (baseline DSP, always available).
    Analysis,
}

/// One per-track menu entry, with honest availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMenuItem {
    /// The action.
    pub action: TrackAction,
    /// Display label.
    pub label: &'static str,
    /// Whether the option is available.
    pub available: bool,
    /// Why the option is unavailable (empty when available).
    pub explanation: String,
}

/// One produced stem in the player/mixer view.
#[derive(Debug, Clone, PartialEq)]
pub struct StemRow {
    /// Stem name (category).
    pub name: String,
    /// Path inside the workspace.
    pub path: String,
    /// Muted state.
    pub muted: bool,
    /// Volume gain in [0, 1].
    pub gain: f32,
    /// Per-track options menu.
    pub menu: Vec<TrackMenuItem>,
}

/// A rendered error surface (distinct per error class).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorSurface {
    /// Stable error class code (one of the ten classes).
    pub class: &'static str,
    /// Short title.
    pub title: String,
    /// Full user-facing message.
    pub message: String,
}

/// The application state (drivable headless; bound by the Slint layer).
pub struct AppState {
    screen: Screen,
    workspace: Option<Workspace>,
    settings: Settings,
    registry: Option<ModelRegistry>,
    input_path: Option<PathBuf>,
    categories: Vec<CategoryRow>,
    progress: Option<ProgressView>,
    running: bool,
    cancel_requested: bool,
    stems: Vec<StemRow>,
    error: Option<ErrorSurface>,
    /// Whether a verified transcription model is installed (MIDI export
    /// gating).
    transcription_verified: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates the initial state (workspace-selection screen).
    #[must_use]
    pub fn new() -> Self {
        Self {
            screen: Screen::WorkspaceSelect,
            workspace: None,
            settings: Settings::default(),
            registry: None,
            input_path: None,
            categories: Vec::new(),
            progress: None,
            running: false,
            cancel_requested: false,
            stems: Vec::new(),
            error: None,
            transcription_verified: false,
        }
    }

    /// The current screen.
    #[must_use]
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// The open workspace, if any.
    #[must_use]
    pub fn workspace(&self) -> Option<&Workspace> {
        self.workspace.as_ref()
    }

    /// The current settings (palette lives here).
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The current palette.
    #[must_use]
    pub fn palette(&self) -> &ColorPalette {
        &self.settings.palette
    }

    /// Opens a workspace, loads its settings + model registry, refreshes
    /// category availability, and moves to the ingestion screen.
    ///
    /// # Errors
    ///
    /// Propagates workspace/settings/registry errors.
    pub fn open_workspace(&mut self, path: &Path) -> Result<(), ErisError> {
        let ws = Workspace::open(path)?;
        self.settings = Settings::load(&ws)?;
        self.registry = Some(ModelRegistry::load(&ws)?);
        self.workspace = Some(ws);
        self.refresh_categories();
        self.screen = Screen::Ingest;
        Ok(())
    }

    /// Recomputes category rows from the registry (honest availability).
    ///
    /// The registry is reloaded from the workspace: model installation
    /// happens outside the UI (model management), and the track-selection
    /// screen must reflect what is actually registered on disk.
    pub fn refresh_categories(&mut self) {
        if let Some(ws) = &self.workspace {
            self.registry = ModelRegistry::load(ws).ok();
        }
        let Some(registry) = &self.registry else {
            self.categories.clear();
            return;
        };
        let previous: Vec<bool> = self.categories.iter().map(|r| r.selected).collect();
        self.categories = StemCategory::ALL
            .iter()
            .enumerate()
            .map(|(i, category)| {
                let (enabled, explanation) = match registry.availability(*category) {
                    Availability::Enabled { models } => {
                        (true, format!("Provided by: {}.", models.join(", ")))
                    }
                    Availability::Disabled { reason } => (false, reason),
                };
                CategoryRow {
                    category: *category,
                    enabled,
                    explanation,
                    selected: enabled && previous.get(i).copied().unwrap_or(false),
                }
            })
            .collect();
    }

    /// The category rows of the track-selection screen.
    #[must_use]
    pub fn categories(&self) -> &[CategoryRow] {
        &self.categories
    }

    /// Toggles a category selection. Disabled categories are
    /// unselectable (the selection does not change).
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when the category is
    /// unknown.
    pub fn toggle_category(&mut self, category: StemCategory) -> Result<bool, ErisError> {
        let Some(row) = self.categories.iter_mut().find(|r| r.category == category) else {
            return Err(ErisError::IncompatibleFormat {
                detail: format!("unknown category '{category}'"),
            });
        };
        if !row.enabled {
            return Ok(false); // unselectable, explanation stands
        }
        row.selected = !row.selected;
        Ok(true)
    }

    /// The selected (and enabled) categories — the separation plan.
    #[must_use]
    pub fn selection(&self) -> Vec<StemCategory> {
        self.categories
            .iter()
            .filter(|r| r.enabled && r.selected)
            .map(|r| r.category)
            .collect()
    }

    /// The ingested input path, if any.
    #[must_use]
    pub fn input_path(&self) -> Option<&Path> {
        self.input_path.as_deref()
    }

    /// Records the ingested input and moves to track selection.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] for an empty path.
    pub fn import_input(&mut self, path: &Path) -> Result<(), ErisError> {
        if path.as_os_str().is_empty() {
            return Err(ErisError::IncompatibleFormat {
                detail: "input path is empty".to_string(),
            });
        }
        self.input_path = Some(path.to_path_buf());
        self.refresh_categories();
        self.screen = Screen::TrackSelect;
        Ok(())
    }

    /// Whether START is possible (at least one selected category).
    #[must_use]
    pub fn can_start(&self) -> bool {
        !self.selection().is_empty()
    }

    /// Starts a run: progress screen, cancel available.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::IncompatibleFormat`] when nothing is selected
    /// or no input was ingested.
    pub fn start(&mut self) -> Result<(), ErisError> {
        if !self.can_start() {
            return Err(ErisError::IncompatibleFormat {
                detail: "select at least one track category to start".to_string(),
            });
        }
        if self.input_path.is_none() {
            return Err(ErisError::IncompatibleFormat {
                detail: "no input ingested".to_string(),
            });
        }
        self.running = true;
        self.cancel_requested = false;
        self.progress = Some(ProgressView {
            percent: 0.0,
            eta_seconds: None,
            note: "starting".to_string(),
        });
        self.screen = Screen::Running;
        Ok(())
    }

    /// Updates the live progress view (percentage + ETA + note).
    pub fn on_progress(&mut self, percent: f32, eta_seconds: Option<f32>, note: &str) {
        if !self.running {
            return;
        }
        self.progress = Some(ProgressView {
            percent: percent.clamp(0.0, 100.0),
            eta_seconds,
            note: note.to_string(),
        });
    }

    /// The current progress view.
    #[must_use]
    pub fn progress(&self) -> Option<&ProgressView> {
        self.progress.as_ref()
    }

    /// Whether a run is in progress (cancel control availability).
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Requests cancellation (safe: the run stops cleanly; no partial
    /// results are presented as valid).
    pub fn cancel(&mut self) {
        if self.running {
            self.cancel_requested = true;
        }
    }

    /// Whether cancellation has been requested.
    #[must_use]
    pub fn cancel_requested(&self) -> bool {
        self.cancel_requested
    }

    /// Finishes a run with the produced stems; moves to the player.
    pub fn finish_run(&mut self, stems: Vec<StemRow>) {
        self.running = false;
        self.progress = None;
        self.stems = stems;
        self.screen = Screen::Player;
    }

    /// Fails a run: records the error surface and returns to track
    /// selection (no partial results presented as valid).
    pub fn fail_run(&mut self, err: &ErisError) {
        self.running = false;
        self.progress = None;
        self.show_error(err);
        self.screen = Screen::TrackSelect;
    }

    /// The player stems.
    #[must_use]
    pub fn stems(&self) -> &[StemRow] {
        &self.stems
    }

    /// Sets a stem's mute state (player mixer).
    pub fn set_muted(&mut self, index: usize, muted: bool) {
        if let Some(row) = self.stems.get_mut(index) {
            row.muted = muted;
        }
    }

    /// Sets a stem's gain (player mixer).
    pub fn set_gain(&mut self, index: usize, gain: f32) {
        if let Some(row) = self.stems.get_mut(index) {
            row.gain = gain.clamp(0.0, 1.0);
        }
    }

    /// Builds the per-track options menu for a stem (honest
    /// availability: unavailable entries carry an explanation).
    #[must_use]
    pub fn track_menu(&self, index: usize) -> Vec<TrackMenuItem> {
        if self.stems.get(index).is_none() {
            return Vec::new();
        }
        vec![
            TrackMenuItem {
                action: TrackAction::ExportAudio,
                label: "Export to audio",
                available: true,
                explanation: String::new(),
            },
            TrackMenuItem {
                action: TrackAction::ExportMidi,
                label: "Export to MIDI",
                available: self.transcription_verified,
                explanation: if self.transcription_verified {
                    String::new()
                } else {
                    "Requires a verified transcription model (none installed).".to_string()
                },
            },
            TrackMenuItem {
                action: TrackAction::Analysis,
                label: "Musical analysis",
                available: true,
                explanation: String::new(),
            },
        ]
    }

    /// Whether the configured-mix export (bounce) option is present.
    #[must_use]
    pub fn has_mix_export(&self) -> bool {
        !self.stems.is_empty()
    }

    /// Sets whether a verified transcription model is installed.
    pub fn set_transcription_verified(&mut self, verified: bool) {
        self.transcription_verified = verified;
    }

    /// Opens the settings screen.
    pub fn open_settings(&mut self) {
        self.screen = Screen::Settings;
    }

    /// Closes the settings screen (back to the player when stems exist,
    /// otherwise workspace selection).
    pub fn close_settings(&mut self) {
        self.screen = if self.stems.is_empty() {
            Screen::WorkspaceSelect
        } else {
            Screen::Player
        };
    }

    /// Edits a palette token (validates hex; persists when a workspace
    /// is open) — the UI reflects it immediately.
    ///
    /// # Errors
    ///
    /// Propagates palette validation and settings-save errors.
    pub fn set_palette_token(&mut self, token: &str, value: &str) -> Result<(), ErisError> {
        self.settings.palette.set(token, value.to_string())?;
        if let Some(ws) = &self.workspace {
            self.settings.save(ws)?;
        }
        Ok(())
    }

    /// Resets the palette to the shipped defaults (and persists).
    ///
    /// # Errors
    ///
    /// Propagates settings-save errors.
    pub fn reset_palette(&mut self) -> Result<(), ErisError> {
        self.settings.palette.reset();
        if let Some(ws) = &self.workspace {
            self.settings.save(ws)?;
        }
        Ok(())
    }

    /// Renders an error as its distinct surface (one per class).
    pub fn show_error(&mut self, err: &ErisError) -> &ErrorSurface {
        let (title, message) = match err {
            ErisError::ModelAbsent { model } => (
                "Model not installed",
                format!(
                    "The model '{model}' is not installed. Install it explicitly to enable this feature."
                ),
            ),
            ErisError::IncorrectHash { model } => (
                "Model integrity check failed",
                format!(
                    "The installed model '{model}' does not match its recorded SHA-256 hash. Reinstall it from the registered source."
                ),
            ),
            ErisError::IncompatibleFormat { detail } => (
                "Unsupported or invalid input",
                format!("The input could not be processed: {detail}"),
            ),
            ErisError::InsufficientMemory { detail } => (
                "Not enough memory",
                format!("This operation needs more memory than is available: {detail}"),
            ),
            ErisError::GpuIncompatible { detail } => (
                "GPU backend unavailable",
                format!("The GPU backend is not compatible or not verified: {detail}"),
            ),
            ErisError::PermissionDenied { path } => (
                "Permission denied",
                format!("Access to '{path}' was denied."),
            ),
            ErisError::FileLocked { path } => (
                "File locked by another application",
                format!("'{path}' is locked by another application. Close it and retry."),
            ),
            ErisError::NetworkPathDisconnected { url } => (
                "Network path disconnected",
                format!("The network location '{url}' became unavailable."),
            ),
            ErisError::AudioDeviceUnavailable { device } => (
                "No audio output device",
                format!("No usable audio output device ('{device}'). Connect one and retry."),
            ),
            ErisError::UserCancelled => (
                "Operation cancelled",
                "The operation was cancelled. No partial results were kept.".to_string(),
            ),
        };
        self.error = Some(ErrorSurface {
            class: err.class(),
            title: title.to_string(),
            message,
        });
        self.error.as_ref().expect("just set")
    }

    /// Shows a non-error notice on the message surface (e.g. export or
    /// analysis completed). Notices share the surface with errors; the
    /// class is `"notice"`.
    pub fn show_notice(&mut self, title: &str, message: &str) {
        self.error = Some(ErrorSurface {
            class: "notice",
            title: title.to_string(),
            message: message.to_string(),
        });
    }

    /// The current error surface, if any.
    #[must_use]
    pub fn error(&self) -> Option<&ErrorSurface> {
        self.error.as_ref()
    }

    /// Dismisses the error surface.
    pub fn dismiss_error(&mut self) {
        self.error = None;
    }
}
