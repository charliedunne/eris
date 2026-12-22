//! Headless command-line entry point for eris.
//!
//! Used by CI and the verification suites to run jobs without a UI.

use std::process::ExitCode;

/// Prints usage information.
fn print_usage() {
    println!(
        "{} v{} (headless CLI)",
        eris_core::app_name(),
        env!("CARGO_PKG_VERSION")
    );
    println!("commands:");
    println!("  audio-check   Check the default audio output device");
}

/// Checks the default audio output device and reports the result.
///
/// Exits with failure and the distinct error class when no device is
/// available (never silent).
fn audio_check() -> ExitCode {
    let mixer = eris_audio::mixer::StemMixer::new(44100, 2);
    let player = eris_audio::player::Player::new(mixer);
    match player.check_audio_device() {
        Ok(description) => {
            println!("OK: default output device: {description}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            ExitCode::FAILURE
        }
    }
}

/// CLI entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("audio-check") => audio_check(),
        _ => {
            print_usage();
            ExitCode::SUCCESS
        }
    }
}
