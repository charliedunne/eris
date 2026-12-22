//! Verification tests for the audio engine (spec: audio-ingestion,
//! player-mixer — decoding, mixer gain/mute, transport, device errors).

use std::path::Path;

use eris_audio::decoder::{decode_file, import_to_workspace};
use eris_audio::mixer::StemMixer;
use eris_audio::player::{Player, TransportState};
use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

/// Path of a test fixture.
fn fixture(name: &str) -> std::path::PathBuf {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    path.push("tests/fixtures");
    path.push(name);
    path
}

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-audio-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

// ---------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------

/// Scenario: local file import — wav, mp3, and ogg decode to samples.
#[test]
fn decodes_supported_formats() {
    for (name, expected_channels) in [("tone.wav", 1u16), ("tone.mp3", 1), ("tone.ogg", 1)] {
        let decoded =
            decode_file(&fixture(name)).unwrap_or_else(|e| panic!("{name} must decode: {e}"));
        assert!(
            decoded.sample_rate == 44100,
            "{name}: sample rate {} != 44100",
            decoded.sample_rate
        );
        assert_eq!(decoded.channels, expected_channels, "{name}: channels");
        // ~1 second of audio (codec padding tolerated).
        let frames = decoded.samples.len() / usize::from(decoded.channels);
        let seconds = frames as f32 / decoded.sample_rate as f32;
        assert!(
            (0.7..1.6).contains(&seconds),
            "{name}: duration {seconds}s out of expected range"
        );
        // A 440 Hz sine is not silence.
        assert!(
            decoded.samples.iter().any(|&s| s.abs() > 0.01),
            "{name}: decoded audio is silent"
        );
    }
}

/// Scenario: unsupported format — the incompatible-format error class.
#[test]
fn unsupported_format_reports_class() {
    let err = decode_file(&fixture("notaudio.txt")).expect_err("txt must not decode");
    assert!(matches!(err, ErisError::IncompatibleFormat { .. }));
}

/// A missing file fails with a typed error (never a panic).
#[test]
fn missing_file_reports_error() {
    let err = decode_file(Path::new("/nonexistent/tone.wav")).expect_err("must fail");
    assert!(matches!(
        err,
        ErisError::IncompatibleFormat { .. } | ErisError::PermissionDenied { .. }
    ));
}

/// Scenario: processing works on a local working copy inside the
/// workspace (import copies the source file in).
#[test]
fn import_creates_working_copy_inside_workspace() {
    let root = temp_root("import");
    let ws = Workspace::open(&root).expect("workspace");

    let src = fixture("tone.wav");
    let dest = import_to_workspace(&ws, &src).expect("import");

    assert!(dest.exists(), "working copy must exist");
    assert!(
        dest.starts_with(&root),
        "working copy must be inside the workspace"
    );
    assert_eq!(
        std::fs::metadata(&dest).unwrap().len(),
        std::fs::metadata(&src).unwrap().len()
    );

    // The copy decodes like the original.
    let decoded = decode_file(&dest).expect("decode working copy");
    assert!(decoded.sample_rate == 44100);

    std::fs::remove_dir_all(&root).ok();
}

// ---------------------------------------------------------------------
// Mixer
// ---------------------------------------------------------------------

/// A mono mixer at 44.1 kHz with one track of three samples.
fn test_mixer() -> StemMixer {
    let mut mixer = StemMixer::new(44100, 1);
    mixer.add_track("lead", vec![1.0, -1.0, 0.5], 1);
    mixer
}

/// Scenario: per-track volume — gain is applied linearly.
#[test]
fn mixer_gain_is_linear() {
    let mixer = test_mixer();
    mixer.set_gain(0, 0.5);
    let out = mixer.render_range(0, 3);
    assert_eq!(out, vec![0.5, -0.5, 0.25]);
}

/// Scenario: mute a stem — the stem becomes silent while the mixer
/// keeps working.
#[test]
fn mixer_mute_silences_track() {
    let mixer = test_mixer();
    mixer.set_muted(0, true);
    let out = mixer.render_range(0, 3);
    assert!(out.iter().all(|&v| v == 0.0), "muted track must be silent");

    mixer.set_muted(0, false);
    let out = mixer.render_range(0, 3);
    assert_eq!(out, vec![1.0, -1.0, 0.5]);
}

/// Scenario: synchronized playback — two tracks mix sample-aligned.
#[test]
fn mixer_mixes_tracks_in_sync() {
    let mut mixer = StemMixer::new(44100, 1);
    mixer.add_track("a", vec![0.5, 0.5, 0.5], 1);
    mixer.add_track("b", vec![0.25, 0.25, 0.25], 1);
    let out = mixer.render_range(0, 3);
    assert_eq!(out, vec![0.75, 0.75, 0.75]);

    // Muting one track leaves the other untouched (no interference).
    mixer.set_muted(1, true);
    let out = mixer.render_range(0, 3);
    assert_eq!(out, vec![0.5, 0.5, 0.5]);
}

/// Rendering beyond a track's end yields silence for the missing part.
#[test]
fn mixer_out_of_range_is_silence() {
    let mixer = test_mixer();
    let out = mixer.render_range(0, 6);
    assert_eq!(out.len(), 6);
    assert_eq!(&out[3..], &[0.0, 0.0, 0.0]);
    assert_eq!(&out[0..3], &[1.0, -1.0, 0.5]);
}

/// Loud sums clamp instead of overflowing.
#[test]
fn mixer_clamps_overflow() {
    let mut mixer = StemMixer::new(44100, 1);
    mixer.add_track("a", vec![1.0], 1);
    mixer.add_track("b", vec![1.0], 1);
    mixer.set_gain(0, 2.0);
    let out = mixer.render_range(0, 1);
    assert_eq!(out, vec![1.0], "sum must clamp to 1.0");
}

// ---------------------------------------------------------------------
// Player / transport
// ---------------------------------------------------------------------

/// Scenario: transport controls — play/pause/stop/seek semantics.
#[test]
fn transport_controls() {
    let mixer = StemMixer::new(44100, 1);
    let mut holder = mixer;
    holder.add_track("t", vec![0.5; 1000], 1);
    let player = Player::new(holder);

    assert_eq!(player.state(), TransportState::Stopped);
    assert_eq!(player.position(), 0);

    player.play();
    assert_eq!(player.state(), TransportState::Playing);

    // Rendering advances the position by the rendered frames.
    let block = player.render_next_block(100);
    assert_eq!(block.len(), 100);
    assert!(block.iter().all(|&v| (v - 0.5).abs() < 1e-6));
    assert_eq!(player.position(), 100);

    // Pause keeps the position and silences rendering.
    player.pause();
    assert_eq!(player.state(), TransportState::Paused);
    let block = player.render_next_block(100);
    assert!(block.iter().all(|&v| v == 0.0));
    assert_eq!(player.position(), 100, "pause must not advance");

    // Resume continues from the paused position.
    player.play();
    player.render_next_block(50);
    assert_eq!(player.position(), 150);

    // Seek moves the position.
    player.seek(300);
    assert_eq!(player.position(), 300);

    // Stop resets to the beginning.
    player.stop();
    assert_eq!(player.state(), TransportState::Stopped);
    assert_eq!(player.position(), 0);
}

/// Scenario: audio device handling — when no output device is
/// available, the audio-device-unavailable class is reported (never a
/// silent failure). On machines with a device, the check succeeds.
#[test]
fn audio_device_check_reports_class_or_success() {
    let mixer = StemMixer::new(44100, 1);
    let player = Player::new(mixer);
    match player.check_audio_device() {
        Ok(name) => assert!(!name.is_empty()),
        Err(err) => {
            assert!(
                matches!(err, ErisError::AudioDeviceUnavailable { .. }),
                "expected audio-device-unavailable class, got {err:?}"
            );
        }
    }
}
