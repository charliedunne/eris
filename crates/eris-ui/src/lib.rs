//! eris UI: the Slint frontend bound to the headless-testable state
//! machine ([`state`]). Every control is wired to a real operation:
//! workspace open, ingestion, category toggling (honest availability),
//! separation runs (deterministic verification pipeline, honestly
//! labeled in the run report), live player with mixer, per-track
//! export/analysis, configured-mix bounce, and palette editing.

pub mod state;

slint::include_modules!();

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use eris_audio::decoder::decode_file;
use eris_audio::mixer::StemMixer;
use eris_audio::player::{Player, TransportState};
use eris_core::error::ErisError;
use eris_export::encoder::{AudioFormat, export_audio};
use eris_models::category::StemCategory;
use eris_separation::pipeline::{ProgressUpdate, SeparationPipeline};
use eris_separation::stage::{Mix, PartitionStage, SeparationStage};
use state::{AppState, Screen, TrackAction};

/// Per-session state shared between the UI thread and worker threads.
///
/// The audio output stream is NOT stored here: cpal streams are not
/// Send, so it lives in a UI-thread local ([`OUTPUT_STREAM`]).
pub struct Session {
    /// The headless state machine (single source of truth).
    state: AppState,
    /// Live player (created when a run completes).
    player: Option<Arc<Player>>,
    /// Total frames of the mixed track (seek/position reference).
    mix_frames: usize,
    /// Cancellation flag of the in-progress run.
    cancel: Option<Arc<AtomicBool>>,
}

type Shared = Arc<Mutex<Session>>;

thread_local! {
    /// The audio output stream, kept alive on the UI thread for the
    /// application's lifetime (cpal streams are not Send).
    static OUTPUT_STREAM: std::cell::RefCell<Option<cpal::Stream>> =
        const { std::cell::RefCell::new(None) };
}

/// Palette tokens in display order (docs/design-system.md).
const PALETTE_TOKENS: [&str; 9] = [
    "background",
    "surface",
    "text",
    "text_muted",
    "accent",
    "accent_secondary",
    "success",
    "warning",
    "danger",
];

/// Parses a palette hex value (`#rrggbb`) into a Slint color
/// (black on failure).
fn slint_color(hex: &str) -> slint::Color {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() == 6
        && let Ok(r) = u8::from_str_radix(&hex[0..2], 16)
        && let Ok(g) = u8::from_str_radix(&hex[2..4], 16)
        && let Ok(b) = u8::from_str_radix(&hex[4..6], 16)
    {
        return slint::Color::from_argb_u8(255, r, g, b);
    }
    slint::Color::from_argb_u8(255, 0, 0, 0)
}

/// Mixes multi-channel samples down to mono (analysis operates on mono).
fn mix_to_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Syncs all UI properties from the session state.
fn sync(ui: &App, session: &Session) {
    let st = &session.state;
    let pal = &st.settings().palette;
    let token = |name: &str| pal.get(name).unwrap_or_default();
    ui.set_palette_background(slint_color(token("background")));
    ui.set_palette_surface(slint_color(token("surface")));
    ui.set_palette_text(slint_color(token("text")));
    ui.set_palette_text_muted(slint_color(token("text_muted")));
    ui.set_palette_accent(slint_color(token("accent")));
    ui.set_palette_accent_secondary(slint_color(token("accent_secondary")));
    ui.set_palette_success(slint_color(token("success")));
    ui.set_palette_warning(slint_color(token("warning")));
    ui.set_palette_danger(slint_color(token("danger")));

    ui.set_current_screen(match st.screen() {
        Screen::WorkspaceSelect => 0,
        Screen::Ingest => 1,
        Screen::TrackSelect => 2,
        Screen::Running => 3,
        Screen::Player => 4,
        Screen::Settings => 5,
    });
    if let Some(ws) = st.workspace() {
        ui.set_active_workspace(ws.root().display().to_string().into());
    }

    let categories: Vec<CategoryItem> = st
        .categories()
        .iter()
        .map(|r| CategoryItem {
            name: r.category.as_str().into(),
            enabled: r.enabled,
            explanation: r.explanation.clone().into(),
            selected: r.selected,
        })
        .collect();
    ui.set_categories(slint::ModelRc::new(slint::VecModel::from(categories)));

    let stems: Vec<StemItem> = st
        .stems()
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let menu = st.track_menu(i);
            let midi = menu.iter().find(|m| m.action == TrackAction::ExportMidi);
            StemItem {
                name: row.name.clone().into(),
                path: row.path.clone().into(),
                muted: row.muted,
                gain: row.gain,
                midi_available: midi.is_some_and(|m| m.available),
                midi_explanation: midi
                    .map(|m| m.explanation.clone())
                    .unwrap_or_default()
                    .into(),
            }
        })
        .collect();
    ui.set_stems(slint::ModelRc::new(slint::VecModel::from(stems)));

    let rows: Vec<PaletteTokenRow> = PALETTE_TOKENS
        .iter()
        .map(|t| PaletteTokenRow {
            token: (*t).into(),
            value: token(t).into(),
            color: slint_color(token(t)),
        })
        .collect();
    ui.set_palette_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    let token_names: Vec<slint::SharedString> =
        PALETTE_TOKENS.iter().map(|t| (*t).into()).collect();
    ui.set_palette_token_names(slint::ModelRc::new(slint::VecModel::from(token_names)));

    ui.set_can_start(st.can_start());
    ui.set_running(st.is_running());
    if let Some(p) = st.progress() {
        ui.set_progress_percent(p.percent);
        ui.set_progress_note(p.note.clone().into());
        ui.set_progress_eta(
            p.eta_seconds
                .map(|e| format!("ETA {e:.0}s"))
                .unwrap_or_default()
                .into(),
        );
    }
    match st.error() {
        Some(e) => {
            ui.set_has_error(true);
            ui.set_error_title(e.title.clone().into());
            ui.set_error_message(e.message.clone().into());
            ui.set_error_class(e.class.to_string().into());
        }
        None => {
            ui.set_has_error(false);
            ui.set_error_title(slint::SharedString::default());
            ui.set_error_message(slint::SharedString::default());
            ui.set_error_class(slint::SharedString::default());
        }
    }

    let playing = session
        .player
        .as_ref()
        .is_some_and(|p| p.state() == TransportState::Playing);
    ui.set_playing(playing);
    let position = match (&session.player, session.mix_frames) {
        (Some(p), frames) if frames > 0 => (p.position() as f32 / frames as f32).clamp(0.0, 1.0),
        _ => 0.0,
    };
    ui.set_play_position(position);
    ui.set_has_mix_export(st.has_mix_export());
}

/// Resyncs the UI from the shared session (when the window is alive).
fn resync(shared: &Shared, weak: &slint::Weak<App>) {
    if let Some(ui) = weak.upgrade() {
        let session = shared.lock().expect("session lock");
        sync(&ui, &session);
    }
}

/// Runs the application with the given initial state.
///
/// # Errors
///
/// Propagates Slint platform errors.
pub fn run(initial: AppState) -> Result<(), slint::PlatformError> {
    let shared: Shared = Arc::new(Mutex::new(Session {
        state: initial,
        player: None,
        mix_frames: 0,
        cancel: None,
    }));
    let ui = App::new()?;
    {
        let session = shared.lock().expect("session lock");
        sync(&ui, &session);
    }
    let weak = ui.as_weak();

    // ---- Workspace selection ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_workspace_opened(move |path| {
            {
                let mut session = shared.lock().expect("session lock");
                if let Err(err) = session.state.open_workspace(Path::new(&path)) {
                    session.state.show_error(&err);
                }
            }
            resync(&shared, &weak);
        });
    }

    // ---- Ingestion ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_input_imported(move |path| {
            {
                let mut session = shared.lock().expect("session lock");
                if let Err(err) = session.state.import_input(Path::new(&path)) {
                    session.state.show_error(&err);
                }
            }
            resync(&shared, &weak);
        });
    }

    // ---- Track selection ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_category_toggled(move |idx| {
            {
                let mut session = shared.lock().expect("session lock");
                if let Some(category) = session
                    .state
                    .categories()
                    .get(idx as usize)
                    .map(|r| r.category)
                {
                    let _ = session.state.toggle_category(category);
                }
            }
            resync(&shared, &weak);
        });
    }

    // ---- START: run the (deterministic, honestly labeled) pipeline ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_start_requested(move || {
            let (input, selection, ws, run_id) = {
                let mut session = shared.lock().expect("session lock");
                if let Err(err) = session.state.start() {
                    session.state.show_error(&err);
                    drop(session);
                    resync(&shared, &weak);
                    return;
                }
                let input = session.state.input_path().map(Path::to_path_buf);
                let selection = session.state.selection();
                let ws = session.state.workspace().cloned();
                let run_id = eris_separation::report::RunReport::new_run_id();
                (input, selection, ws, run_id)
            };
            let (Some(input), Some(ws)) = (input, ws) else {
                resync(&shared, &weak);
                return;
            };
            let cancel = Arc::new(AtomicBool::new(false));
            shared.lock().expect("session lock").cancel = Some(cancel.clone());

            let shared_w = shared.clone();
            std::thread::spawn(move || {
                // Decode the input.
                let decoded = match decode_file(&input) {
                    Ok(d) => d,
                    Err(err) => {
                        let mut session = shared_w.lock().expect("session lock");
                        session.state.fail_run(&err);
                        // The UI timer refreshes the view within ~250 ms.
                        return;
                    }
                };
                let mix_frames = decoded.samples.len() / decoded.channels.max(1) as usize;
                let mix = Mix {
                    samples: decoded.samples,
                    sample_rate: decoded.sample_rate,
                    channels: decoded.channels,
                };
                // Deterministic verification stages — honestly labeled in
                // the run report (never presented as model separation).
                let stages: Vec<Arc<dyn SeparationStage>> = vec![Arc::new(PartitionStage::new(
                    "verification-partition",
                    vec![
                        (StemCategory::Vocals, 0),
                        (StemCategory::FullDrums, 1),
                        (StemCategory::Bass, 2),
                    ],
                ))];
                let pipeline = SeparationPipeline::new(stages);
                let plan = pipeline.plan(&selection);

                // Progress lands in the shared state; the UI polls it
                // with its timer (no cross-thread UI calls).
                let shared_p = shared_w.clone();
                let result = pipeline.execute_with_run_id(
                    &plan,
                    &mix,
                    &run_id,
                    &cancel,
                    &|u: ProgressUpdate| {
                        let mut session = shared_p.lock().expect("session lock");
                        session.state.on_progress(
                            u.percent as f32,
                            u.eta_seconds.map(|e| e as f32),
                            &u.note,
                        );
                    },
                );

                let mut session = shared_w.lock().expect("session lock");
                match result {
                    Ok(res) => {
                        // Write stems + Other inside the workspace.
                        let mut rows = Vec::new();
                        for (category, stem) in &res.stems {
                            let name = category.as_str();
                            if let Ok(bytes) = eris_export::wav::wav_bytes_16bit(
                                &stem.samples,
                                stem.sample_rate,
                                stem.channels,
                            ) && let Ok(path) = ws.write_file(
                                &PathBuf::from("stems").join(format!("{name}.wav")),
                                &bytes,
                            ) {
                                rows.push(state::StemRow {
                                    name: name.to_string(),
                                    path: path.display().to_string(),
                                    muted: false,
                                    gain: 1.0,
                                    menu: Vec::new(),
                                });
                            }
                        }
                        if let Some(other) = &res.other
                            && let Ok(bytes) = eris_export::wav::wav_bytes_16bit(
                                &other.samples,
                                other.sample_rate,
                                other.channels,
                            )
                            && let Ok(path) = ws.write_file(Path::new("stems/other.wav"), &bytes)
                        {
                            rows.push(state::StemRow {
                                name: "other".to_string(),
                                path: path.display().to_string(),
                                muted: false,
                                gain: 1.0,
                                menu: Vec::new(),
                            });
                        }
                        // Build the live mixer from the written stems.
                        let mut mixer: Option<StemMixer> = None;
                        for row in &rows {
                            if let Ok(d) = decode_file(&ws.root().join(&row.path)) {
                                match &mut mixer {
                                    Some(m) => {
                                        m.add_track(&row.name, d.samples, d.channels);
                                    }
                                    None => {
                                        let mut m = StemMixer::new(d.sample_rate, d.channels);
                                        m.add_track(&row.name, d.samples, d.channels);
                                        mixer = Some(m);
                                    }
                                }
                            }
                        }
                        session.state.finish_run(rows);
                        session.mix_frames = mix_frames;
                        session.player = mixer.map(Player::new).map(Arc::new);
                        session.cancel = None;
                        session.state.show_notice(
                            "Run complete",
                            &format!("Stems written to the workspace (run {run_id})."),
                        );
                    }
                    Err(err) => {
                        let eris_err = ErisError::IncompatibleFormat {
                            detail: format!("{err}"),
                        };
                        session.state.fail_run(&eris_err);
                    }
                }
                // The UI timer refreshes the view within ~250 ms.
            });
        });
    }

    // ---- Cancel ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_cancel_requested(move || {
            {
                let mut session = shared.lock().expect("session lock");
                if let Some(cancel) = &session.cancel {
                    cancel.store(true, Ordering::SeqCst);
                }
                session.state.cancel();
            }
            resync(&shared, &weak);
        });
    }

    // ---- Transport ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_play_requested(move || {
            let mut session = shared.lock().expect("session lock");
            if let Some(player) = session.player.clone() {
                // Open the device once; the stream lives in the
                // UI-thread local (kept alive for the app's lifetime).
                let mut open_err = None;
                OUTPUT_STREAM.with(|cell| {
                    let mut cell = cell.borrow_mut();
                    if cell.is_none() {
                        match Player::open_output(&player) {
                            Ok(stream) => *cell = Some(stream),
                            Err(err) => open_err = Some(err),
                        }
                    }
                });
                match open_err {
                    Some(err) => {
                        session.state.show_error(&err);
                    }
                    None => player.play(),
                }
            }
            drop(session);
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_pause_requested(move || {
            if let Some(player) = shared.lock().expect("session lock").player.as_ref() {
                player.pause();
            }
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_stop_requested(move || {
            if let Some(player) = shared.lock().expect("session lock").player.as_ref() {
                player.stop();
            }
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_seek_requested(move |pos| {
            let session = shared.lock().expect("session lock");
            if let (Some(player), frames) = (&session.player, session.mix_frames) {
                player.seek((pos.max(0.0) as usize).min(frames));
            }
            drop(session);
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_position_refreshed(move || resync(&shared, &weak));
    }

    // ---- Mixer (live: state + player) ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_stem_mute_toggled(move |idx, muted| {
            {
                let mut session = shared.lock().expect("session lock");
                session.state.set_muted(idx as usize, muted);
                if let Some(player) = &session.player {
                    player.mixer().set_muted(idx as usize, muted);
                }
            }
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_stem_gain_changed(move |idx, gain| {
            {
                let mut session = shared.lock().expect("session lock");
                session.state.set_gain(idx as usize, gain);
                if let Some(player) = &session.player {
                    player.mixer().set_gain(idx as usize, gain);
                }
            }
            resync(&shared, &weak);
        });
    }

    // ---- Per-track actions ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_export_audio_requested(move |idx, format_idx| {
            let format = match format_idx {
                1 => AudioFormat::Mp3,
                2 => AudioFormat::Ogg,
                _ => AudioFormat::Wav,
            };
            let mut session = shared.lock().expect("session lock");
            let outcome = (|| -> Result<String, ErisError> {
                let row = session.state.stems().get(idx as usize).ok_or_else(|| {
                    ErisError::IncompatibleFormat {
                        detail: "no such stem".to_string(),
                    }
                })?;
                let ws = session
                    .state
                    .workspace()
                    .ok_or_else(|| ErisError::PermissionDenied {
                        path: "workspace".to_string(),
                    })?;
                let decoded = decode_file(&ws.root().join(&row.path))?;
                let out = export_audio(
                    ws,
                    &format!("{}-export", row.name),
                    &decoded.samples,
                    decoded.sample_rate,
                    decoded.channels,
                    format,
                )?;
                Ok(out.display().to_string())
            })();
            match outcome {
                Ok(path) => {
                    session
                        .state
                        .show_notice("Export complete", &format!("Written to {path}"));
                }
                Err(err) => {
                    session.state.show_error(&err);
                }
            }
            drop(session);
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_export_midi_requested(move |_idx| {
            // Defensive: the button is disabled without a verified model.
            let mut session = shared.lock().expect("session lock");
            session.state.show_error(&ErisError::ModelAbsent {
                model: "transcription model".to_string(),
            });
            drop(session);
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_analysis_requested(move |idx| {
            let mut session = shared.lock().expect("session lock");
            let outcome = (|| -> Result<(String, String), ErisError> {
                let row = session.state.stems().get(idx as usize).ok_or_else(|| {
                    ErisError::IncompatibleFormat {
                        detail: "no such stem".to_string(),
                    }
                })?;
                let ws = session
                    .state
                    .workspace()
                    .ok_or_else(|| ErisError::PermissionDenied {
                        path: "workspace".to_string(),
                    })?;
                let decoded = decode_file(&ws.root().join(&row.path))?;
                let mono = mix_to_mono(&decoded.samples, decoded.channels as usize);
                let result = eris_analysis::analyze(&mono, decoded.sample_rate)?;
                let run_id = format!(
                    "analysis-{}-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0),
                    std::process::id()
                );
                let report = serde_json::json!({ "run_id": run_id, "result": result });
                let rel = PathBuf::from(".eris/reports").join(format!("{run_id}.json"));
                let path = ws.write_file(
                    &rel,
                    serde_json::to_string_pretty(&report)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
                Ok((
                    format!("{} | tempo {:.0} BPM", result.method, result.tempo_bpm),
                    path.display().to_string(),
                ))
            })();
            match outcome {
                Ok((summary, path)) => session
                    .state
                    .show_notice("Analysis complete", &format!("{summary} — report: {path}")),
                Err(err) => {
                    session.state.show_error(&err);
                }
            }
            drop(session);
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_mix_export_requested(move || {
            let mut session = shared.lock().expect("session lock");
            let outcome = (|| -> Result<String, ErisError> {
                let ws = session
                    .state
                    .workspace()
                    .ok_or_else(|| ErisError::PermissionDenied {
                        path: "workspace".to_string(),
                    })?;
                let player =
                    session
                        .player
                        .as_ref()
                        .ok_or_else(|| ErisError::IncompatibleFormat {
                            detail: "no mix loaded".to_string(),
                        })?;
                let path =
                    eris_export::bounce::bounce_mix(ws, "mix", player.mixer(), session.mix_frames)?;
                Ok(path.display().to_string())
            })();
            match outcome {
                Ok(path) => {
                    session
                        .state
                        .show_notice("Mix exported", &format!("Configured mix written to {path}"));
                }
                Err(err) => {
                    session.state.show_error(&err);
                }
            }
            drop(session);
            resync(&shared, &weak);
        });
    }

    // ---- Settings / palette ----
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_settings_opened(move || {
            shared.lock().expect("session lock").state.open_settings();
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_settings_closed(move || {
            shared.lock().expect("session lock").state.close_settings();
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_palette_value_changed(move |idx, value| {
            {
                let mut session = shared.lock().expect("session lock");
                if let Some(token) = PALETTE_TOKENS.get(idx as usize)
                    && let Err(err) = session.state.set_palette_token(token, &value)
                {
                    session.state.show_error(&err);
                }
            }
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_palette_reset_requested(move || {
            {
                let mut session = shared.lock().expect("session lock");
                if let Err(err) = session.state.reset_palette() {
                    session.state.show_error(&err);
                }
            }
            resync(&shared, &weak);
        });
    }
    {
        let shared = shared.clone();
        let weak = weak.clone();
        ui.on_error_dismissed(move || {
            shared.lock().expect("session lock").state.dismiss_error();
            resync(&shared, &weak);
        });
    }

    ui.run()
}
