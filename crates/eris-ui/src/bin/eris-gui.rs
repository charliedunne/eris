//! eris desktop application entry point.
//!
//! Launches the Slint UI bound to the headless-testable state machine
//! ([`eris_ui::state::AppState`]). The workspace is selected from the
//! first screen; everything the app writes stays inside it.

fn main() -> std::process::ExitCode {
    let state = eris_ui::state::AppState::new();
    match eris_ui::run(state) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ERROR: UI failed to start: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}
