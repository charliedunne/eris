//! Verification tests for the `export-stems` and `score-export`
//! capabilities (derived from `specs/export-stems/spec.md` and
//! `specs/score-export/spec.md`).

use std::fs;

use eris_audio::decoder::decode_file;
use eris_audio::mixer::StemMixer;
use eris_core::error::ErisError;
use eris_core::workspace::Workspace;
use eris_export::bounce::bounce_mix;
use eris_export::encoder::{AudioFormat, encoder_available, export_audio};
use eris_export::midi::{Note, TranscriptionAdapter, export_transcribed_midi};
use eris_export::musicxml::{
    ChordEvent, ScoreInput, ScoreNote, export_musicxml, limitation_notes, write_musicxml,
};

/// Creates a fresh temporary workspace root.
fn temp_root(name: &str) -> std::path::PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("eris-export-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// A 440 Hz sine test signal (1 second, mono, 44.1 kHz).
fn test_signal() -> Vec<f32> {
    (0..44100)
        .map(|i| ((i as f32) * 0.01 * std::f32::consts::TAU * 440.0 / 441.0).sin())
        .collect()
}

/// A deterministic transcription adapter for MIDI content tests.
struct FixedAdapter {
    verified: bool,
    notes: Vec<Note>,
}

impl TranscriptionAdapter for FixedAdapter {
    fn id(&self) -> &str {
        "fixed-test-adapter"
    }
    fn is_model_verified(&self) -> bool {
        self.verified
    }
    fn transcribe(
        &self,
        _samples: &[f32],
        _sample_rate: u32,
        _channels: u16,
    ) -> Result<Vec<Note>, ErisError> {
        Ok(self.notes.clone())
    }
}

// ---------------------------------------------------------------------
// Audio export
// ---------------------------------------------------------------------

/// Scenario: export a stem to WAV — round-trip decodes within 16-bit
/// quantization tolerance.
#[test]
fn wav_export_roundtrips() {
    let root = temp_root("wav");
    let ws = Workspace::open(&root).expect("workspace");
    let signal = test_signal();

    let path = export_audio(&ws, "stem", &signal, 44100, 1, AudioFormat::Wav).expect("export");
    assert!(path.exists());
    assert!(
        path.starts_with(&root),
        "export must stay inside the workspace"
    );

    let decoded = decode_file(&path).expect("decode exported wav");
    assert_eq!(decoded.sample_rate, 44100);
    assert_eq!(decoded.channels, 1);
    let n = signal.len().min(decoded.samples.len());
    for i in 0..n {
        assert!(
            (signal[i] - decoded.samples[i]).abs() < 1e-3,
            "sample {i} outside 16-bit tolerance"
        );
    }
    fs::remove_dir_all(&root).ok();
}

/// Scenario: export to MP3/OGG — works when an external encoder is
/// explicitly available; otherwise reports the format as unavailable
/// with an explanation (never silent, never a fake file).
#[test]
fn compressed_export_or_graceful_unavailability() {
    let root = temp_root("compressed");
    let ws = Workspace::open(&root).expect("workspace");
    let signal = test_signal();

    for format in [AudioFormat::Mp3, AudioFormat::Ogg] {
        if encoder_available(format) {
            let path = export_audio(&ws, &format!("stem-{format:?}"), &signal, 44100, 1, format)
                .unwrap_or_else(|e| panic!("{format:?} export failed: {e}"));
            assert!(path.exists(), "{format:?} file must exist");
            // Lossy: a rough energy check is enough (same source tone).
            let decoded = decode_file(&path).expect("decode");
            let energy: f32 = decoded.samples.iter().map(|s| s * s).sum();
            assert!(energy > 0.01, "{format:?} export is silent");
        } else {
            // Unavailable: the error must explain, and no file may appear.
            let err = export_audio(&ws, "x", &signal, 44100, 1, format)
                .expect_err("unavailable encoder must error");
            let detail = format!("{err:?}").to_lowercase();
            assert!(
                detail.contains("encoder")
                    || detail.contains("format")
                    || detail.contains("install"),
                "error must explain the unavailability: {err:?}"
            );
        }
    }
    fs::remove_dir_all(&root).ok();
}

/// Scenario: file locked by another application — file-locked error
/// class, existing file untouched.
#[test]
fn locked_target_reports_class_and_preserves_file() {
    use fs2::FileExt;

    let root = temp_root("locked");
    let ws = Workspace::open(&root).expect("workspace");
    let signal = test_signal();

    // Pre-create the target with known content and hold an exclusive lock.
    let exports = root.join("exports");
    fs::create_dir_all(&exports).expect("exports dir");
    let target = exports.join("blocked.wav");
    let known = b"original content".to_vec();
    fs::write(&target, &known).expect("write target");

    let handle = fs::OpenOptions::new()
        .write(true)
        .open(&target)
        .expect("open");
    handle.lock_exclusive().expect("lock");

    let err = export_audio(&ws, "blocked", &signal, 44100, 1, AudioFormat::Wav)
        .expect_err("locked target must fail");
    assert!(
        matches!(err, ErisError::FileLocked { .. }),
        "expected file-locked class, got {err:?}"
    );

    // The existing file must be untouched. Release the lock first:
    // Windows' LockFileEx blocks reads through other handles while
    // locked (Unix locks do not) — the check is equivalent either way.
    handle.unlock().ok();
    assert_eq!(fs::read(&target).expect("read"), known);

    fs::remove_dir_all(&root).ok();
}

// ---------------------------------------------------------------------
// MIDI export
// ---------------------------------------------------------------------

/// Minimal Standard MIDI File note-event parser (test-side reference).
fn parse_smf_notes(bytes: &[u8]) -> Vec<(u8, u8, bool)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    // Skip to the first MTrk chunk.
    while i + 8 <= bytes.len() && &bytes[i..i + 4] != b"MTrk" {
        let len = u32::from_be_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        i += 8 + len;
    }
    if i + 8 > bytes.len() {
        return out;
    }
    // i points at "MTrk": read the track length, then the track data.
    let track_len = u32::from_be_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
    let track_start = i + 8;
    let track_end = (track_start + track_len).min(bytes.len());
    i = track_start;

    let mut _delta = 0u32;
    let mut running_status = 0u8;
    while i < track_end {
        // Variable-length delta.
        let mut value = 0u32;
        loop {
            let b = bytes[i];
            i += 1;
            value = (value << 7) | (b & 0x7f) as u32;
            if b & 0x80 == 0 {
                break;
            }
        }
        _delta += value;
        if i >= track_end {
            break;
        }
        let mut status = bytes[i];
        if status & 0x80 == 0 {
            status = running_status; // running status
        } else {
            i += 1;
            running_status = status;
        }
        if status == 0xff {
            // Meta event (full status byte, NOT masked): type + length + data.
            i += 1;
            let mut len = 0u32;
            loop {
                let b = bytes[i];
                i += 1;
                len = (len << 7) | (b & 0x7f) as u32;
                if b & 0x80 == 0 {
                    break;
                }
            }
            i += len as usize;
        } else {
            let event = status & 0xf0;
            match event {
                0x90 | 0x80 => {
                    let pitch = bytes[i];
                    let velocity = bytes[i + 1];
                    i += 2;
                    let on = event == 0x90 && velocity > 0;
                    out.push((pitch, velocity, on));
                }
                _ => {
                    // Other channel events: 2 data bytes (baseline assumption).
                    i += 2;
                }
            }
        }
    }
    out
}

/// Scenario: export a stem to MIDI — content round-trips through the
/// Standard MIDI File format.
#[test]
fn midi_export_content_roundtrips() {
    let root = temp_root("midi");
    let ws = Workspace::open(&root).expect("workspace");
    let notes = vec![
        Note {
            pitch: 60,
            start_tick: 0,
            end_tick: 480,
            velocity: 100,
        },
        Note {
            pitch: 64,
            start_tick: 480,
            end_tick: 960,
            velocity: 90,
        },
        Note {
            pitch: 67,
            start_tick: 960,
            end_tick: 1440,
            velocity: 80,
        },
    ];
    let adapter = FixedAdapter {
        verified: true,
        notes: notes.clone(),
    };

    let path = export_transcribed_midi(&ws, "piano", &adapter, &test_signal(), 44100, 1)
        .expect("midi export");
    assert!(path.exists());
    assert_eq!(path.extension().unwrap(), "mid");

    let bytes = fs::read(&path).expect("read midi");
    assert_eq!(&bytes[0..4], b"MThd", "must be a Standard MIDI File");
    let events = parse_smf_notes(&bytes);
    let ons: Vec<(u8, u8)> = events
        .iter()
        .filter(|(_, _, on)| *on)
        .map(|&(p, v, _)| (p, v))
        .collect();
    assert_eq!(ons.len(), 3, "three note-ons expected");
    for (expected, actual) in notes.iter().zip(ons.iter()) {
        assert_eq!(actual.0, expected.pitch, "pitch mismatch");
        assert_eq!(actual.1, expected.velocity, "velocity mismatch");
    }
    fs::remove_dir_all(&root).ok();
}

/// Scenario: no transcription model available — explained, and NO file
/// is produced (integrity rule).
#[test]
fn midi_unavailable_produces_no_file() {
    let root = temp_root("midi-unavail");
    let ws = Workspace::open(&root).expect("workspace");
    let adapter = FixedAdapter {
        verified: false,
        notes: vec![],
    };

    let err = export_transcribed_midi(&ws, "piano", &adapter, &test_signal(), 44100, 1)
        .expect_err("unverified model must fail");
    let detail = format!("{err:?}").to_lowercase();
    assert!(
        detail.contains("model") || detail.contains("transcription"),
        "error must explain: {err:?}"
    );
    assert!(
        !root.join("exports").join("piano.mid").exists(),
        "no file may be produced"
    );
    fs::remove_dir_all(&root).ok();
}

// ---------------------------------------------------------------------
// Mix bounce
// ---------------------------------------------------------------------

/// Scenario: bounce the configured mix — muted stem inaudible, gains
/// applied.
#[test]
fn bounce_honors_mute_and_gain() {
    let root = temp_root("bounce");
    let ws = Workspace::open(&root).expect("workspace");

    let mut mixer = StemMixer::new(44100, 1);
    // Track 0: constant 1.0 (will be muted). Track 1: constant 0.5 at gain 0.5 -> 0.25.
    mixer.add_track("a", vec![1.0; 4410], 1);
    mixer.add_track("b", vec![0.5; 4410], 1);
    mixer.set_muted(0, true);
    mixer.set_gain(1, 0.5);

    let path = bounce_mix(&ws, "mix", &mixer, 4410).expect("bounce");
    let decoded = decode_file(&path).expect("decode bounce");

    assert!(
        decoded.samples.iter().all(|&s| (s - 0.25).abs() < 1e-3),
        "bounce must reflect mute + gain (expected ~0.25)"
    );
    fs::remove_dir_all(&root).ok();
}

// ---------------------------------------------------------------------
// MusicXML score export
// ---------------------------------------------------------------------

/// Scenario: score export produces a well-formed MusicXML document
/// openable by notation software.
#[test]
fn musicxml_is_well_formed() {
    let input = ScoreInput {
        title: "Test Song".to_string(),
        melody: vec![
            ScoreNote {
                pitch: 60,
                start_beat: 0,
                duration_beats: 1,
            },
            ScoreNote {
                pitch: 62,
                start_beat: 1,
                duration_beats: 1,
            },
            ScoreNote {
                pitch: 64,
                start_beat: 2,
                duration_beats: 2,
            },
        ],
        harmony: vec![ChordEvent {
            root_pitch: 60,
            quality: "major".to_string(),
            start_beat: 0,
            duration_beats: 4,
        }],
        confidence: 0.95,
        limitations: vec![],
    };

    let xml = write_musicxml(&input).expect("musicxml generation");
    // Well-formedness via a real XML parser (parse success proves it);
    // root element identity via the document text.
    let doc = roxmltree::Document::parse(&xml).expect("must be well-formed XML");
    assert!(doc.descendants().count() > 0, "document must have content");
    assert!(xml.contains("<score-partwise"));
    // Required structural elements.
    let text = xml.as_str();
    assert!(text.contains("<part-list>"));
    assert!(text.contains("<measure"));
    assert!(text.contains("<note>"));
    assert!(text.contains("Test Song"));
}

/// Scenario: low-confidence transcription carries limitation notes.
#[test]
fn musicxml_low_confidence_has_limitation_notes() {
    let low = ScoreInput {
        title: "Low".to_string(),
        melody: vec![ScoreNote {
            pitch: 60,
            start_beat: 0,
            duration_beats: 1,
        }],
        harmony: vec![],
        confidence: 0.3,
        limitations: vec![],
    };
    let notes = limitation_notes(&low);
    assert!(
        !notes.is_empty(),
        "low confidence must produce limitation notes"
    );

    let xml = write_musicxml(&low).expect("musicxml");
    for note in &notes {
        assert!(xml.contains(note), "limitation must appear in the document");
    }

    let high = ScoreInput {
        title: "High".to_string(),
        melody: vec![ScoreNote {
            pitch: 60,
            start_beat: 0,
            duration_beats: 1,
        }],
        harmony: vec![],
        confidence: 0.99,
        limitations: vec![],
    };
    assert!(limitation_notes(&high).is_empty());
}

/// Scenario: score export writes a file inside the workspace.
#[test]
fn musicxml_export_writes_file() {
    let root = temp_root("musicxml");
    let ws = Workspace::open(&root).expect("workspace");
    let input = ScoreInput {
        title: "Exported".to_string(),
        melody: vec![ScoreNote {
            pitch: 60,
            start_beat: 0,
            duration_beats: 1,
        }],
        harmony: vec![],
        confidence: 0.9,
        limitations: vec![],
    };
    let path = export_musicxml(&ws, "score", &input).expect("export");
    assert!(path.exists());
    assert!(path.starts_with(&root));
    fs::remove_dir_all(&root).ok();
}
