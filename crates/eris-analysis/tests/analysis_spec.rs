//! Verification tests for the `music-analysis` capability
//! (derived from `specs/music-analysis/spec.md` scenarios).
//!
//! All reference signals are synthesized deterministically (no external
//! assets): click trains for beats/meter, sustained chords for the
//! chord timeline, a scale+drone for key detection, and repeated
//! pseudo-random sections for structure.

use eris_analysis::{AnalysisResult, ChordQuality, Mode, SectionLabel, analyze};

const SR: u32 = 22050;

/// A pure sine tone.
fn tone(freq: f32, seconds: f32, amp: f32) -> Vec<f32> {
    let n = (seconds * SR as f32) as usize;
    (0..n)
        .map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / SR as f32).sin())
        .collect()
}

/// A sustained chord (sum of sines, normalized).
fn chord_sum(freqs: &[f32], seconds: f32) -> Vec<f32> {
    let n = (seconds * SR as f32) as usize;
    let mut out = vec![0.0; n];
    for f in freqs {
        for (i, s) in out.iter_mut().enumerate() {
            *s +=
                (2.0 * std::f32::consts::PI * f * i as f32 / SR as f32).sin() / freqs.len() as f32;
        }
    }
    out
}

/// A click train at the given tempo; optional accent every `accent_every`
/// beats (louder clicks) to exercise the meter heuristic.
fn click_train(bpm: f32, seconds: f32, accent_every: Option<u32>) -> Vec<f32> {
    let n = (seconds * SR as f32) as usize;
    let mut out = vec![0.0; n];
    let beat = 60.0 / bpm;
    let mut t = 0.0;
    let mut i = 0u32;
    while t < seconds {
        let accent = accent_every.is_some_and(|k| i % k == 0);
        let amp = if accent { 1.0 } else { 0.5 };
        let start = (t * SR as f32) as usize;
        let len = (0.03 * SR as f32) as usize;
        for k in 0..len {
            let idx = start + k;
            if idx < n {
                let env = 1.0 - k as f32 / len as f32;
                out[idx] +=
                    amp * env * (2.0 * std::f32::consts::PI * 1000.0 * k as f32 / SR as f32).sin();
            }
        }
        t += beat;
        i += 1;
    }
    out
}

/// A deterministic pseudo-random C-major-scale section (LCG-seeded).
fn section(seed: u32, seconds: f32) -> Vec<f32> {
    let scale = [261.63, 293.66, 329.63, 349.23, 392.0, 440.0, 493.88, 523.25];
    let note_len = 0.25;
    let mut out = Vec::new();
    let mut rng = seed;
    let mut t = 0.0;
    while t < seconds {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let f = scale[((rng >> 16) % 8) as usize];
        let seg = tone(f, note_len, 0.4);
        for (i, s) in seg.iter().enumerate() {
            out.push(*s * (1.0 - 0.5 * i as f32 / seg.len() as f32));
        }
        t += note_len;
    }
    out.truncate((seconds * SR as f32) as usize);
    out
}

/// A clear C-major reference signal: C-E-G drone plus a scale melody
/// with the tonic emphasized.
fn c_major_signal() -> Vec<f32> {
    let drone = chord_sum(&[261.63, 329.63, 392.0], 4.0);
    let scale = [261.63, 293.66, 329.63, 349.23, 392.0, 440.0, 493.88, 523.25];
    let mut melody = Vec::new();
    let mut t = 0.0;
    let mut i = 0;
    while t < 4.0 {
        let f = scale[i % scale.len()];
        let amp = if i % 8 == 0 { 0.7 } else { 0.35 };
        melody.extend(tone(f, 0.45, amp));
        t += 0.5;
        i += 1;
    }
    drone
        .iter()
        .zip(melody.iter())
        .map(|(d, m)| d * 0.5 + m)
        .collect()
}

/// Find the chord segment covering time `t`.
fn chord_at(res: &AnalysisResult, t: f32) -> Option<&eris_analysis::ChordSegment> {
    res.chords
        .iter()
        .find(|c| c.start_sec <= t && t < c.end_sec)
}

/// Scenario: beats on a reference track — tempo within tolerance.
#[test]
fn beats_and_tempo_within_tolerance() {
    let sig = click_train(120.0, 8.0, None);
    let res = analyze(&sig, SR).expect("analyze");
    assert!(
        (res.tempo_bpm - 120.0).abs() <= 6.0,
        "tempo {} BPM outside tolerance of 120",
        res.tempo_bpm
    );
    assert!(
        (14..=18).contains(&res.beats.len()),
        "expected ~16 beats, got {}",
        res.beats.len()
    );
    // Beats must be monotonically increasing and inside the track.
    for w in res.beats.windows(2) {
        assert!(w[1] > w[0], "beats must increase");
    }
}

/// Scenario: structure returned — sections with labels and time ranges
/// on a track with repeated sections (A A B A, 2 s each).
#[test]
fn structure_sections_with_labels_and_ranges() {
    let a = section(1, 2.0);
    let b = section(2, 2.0);
    let sig = [a.clone(), a.clone(), b.clone(), a.clone()].concat();
    let res = analyze(&sig, SR).expect("analyze");
    assert!(
        res.sections.len() >= 3,
        "expected >= 3 sections, got {}",
        res.sections.len()
    );
    // Coverage: first section starts at the beginning, last ends at the end.
    assert!(res.sections.first().expect("first").start_sec <= 0.1);
    assert!((res.sections.last().expect("last").end_sec - 8.0).abs() <= 0.3);
    // Boundaries near the A->B (4 s) and B->A (6 s) transitions.
    for expected in [4.0, 6.0] {
        assert!(
            res.sections
                .iter()
                .any(|s| (s.start_sec - expected).abs() <= 0.6),
            "no section boundary near {expected}s: {:?}",
            res.sections.iter().map(|s| s.start_sec).collect::<Vec<_>>()
        );
    }
    // Honest labeling: every section carries a label and is an estimate.
    assert!(res.sections.iter().all(|s| s.end_sec > s.start_sec));
    assert!(res.sections.iter().all(|s| s.is_estimate));
    assert_ne!(
        res.sections[0].label,
        SectionLabel::Other,
        "labels must be assigned"
    );
}

/// Scenario: chords per section — a known progression (C major, G major).
#[test]
fn chord_timeline_known_progression() {
    let c = chord_sum(&[261.63, 329.63, 392.0], 2.0); // C major
    let g = chord_sum(&[196.0, 246.94, 293.66], 2.0); // G major
    let sig = [c, g].concat();
    let res = analyze(&sig, SR).expect("analyze");
    let first = chord_at(&res, 1.0).expect("a chord must cover t=1.0s");
    assert_eq!(first.root, 0, "first chord root (C expected)");
    assert_eq!(first.quality, ChordQuality::Major);
    let second = chord_at(&res, 3.0).expect("a chord must cover t=3.0s");
    assert_eq!(second.root, 7, "second chord root (G expected)");
    assert_eq!(second.quality, ChordQuality::Major);
    assert!(res.chords.iter().all(|c| c.is_estimate));
}

/// Scenario: key detection on a track in a clear key (C major).
#[test]
fn key_detection_clear_key() {
    let res = analyze(&c_major_signal(), SR).expect("analyze");
    assert_eq!(res.key.tonic_class, 0, "expected C (tonic class 0)");
    assert_eq!(res.key.mode, Mode::Major);
    assert!(res.key.is_estimate);
}

/// Scenario: modulation reported as estimate — whether detected or not,
/// the result states it as an estimate and the limitation is recorded.
#[test]
fn modulation_marked_as_estimate_with_limitation() {
    let c = chord_sum(&[261.63, 329.63, 392.0], 2.0);
    let g = chord_sum(&[196.0, 246.94, 293.66], 2.0);
    let sig = [c, g].concat();
    let res = analyze(&sig, SR).expect("analyze");
    assert!(res.modulations.iter().all(|m| m.is_estimate));
    assert!(
        res.limitations
            .iter()
            .any(|l| l.to_lowercase().contains("modulation")),
        "limitations must record the modulation method: {:?}",
        res.limitations
    );
    assert!(
        res.report_notes()
            .iter()
            .any(|n| n.to_lowercase().contains("modulation")),
        "report notes must carry the modulation limitation"
    );
}

/// Scenario: meter reported — 4/4 with accented downbeats, marked
/// heuristic.
#[test]
fn meter_reported_as_heuristic_estimate() {
    let sig = click_train(120.0, 8.0, Some(4));
    let res = analyze(&sig, SR).expect("analyze");
    assert_eq!(res.meter.beats_per_bar, 4, "expected 4 beats per bar");
    assert_eq!(res.meter.beat_type, 4);
    assert!(res.meter.is_heuristic);
    assert!(
        res.limitations.iter().any(|l| {
            let l = l.to_lowercase();
            l.contains("meter") || l.contains("time signature")
        }),
        "limitations must record the meter method"
    );
}

/// Scenario: baseline analysis disclosed — every attribute is marked as
/// a baseline/estimate result with its limitations.
#[test]
fn baseline_attributes_disclosed_as_estimates() {
    let sig = click_train(120.0, 4.0, Some(4));
    let res = analyze(&sig, SR).expect("analyze");
    assert_eq!(res.method, "baseline-dsp");
    assert!(res.key.is_estimate);
    assert!(res.meter.is_heuristic);
    assert!(res.chords.iter().all(|c| c.is_estimate));
    assert!(res.sections.iter().all(|s| s.is_estimate));
    assert!(res.modulations.iter().all(|m| m.is_estimate));
    assert!(!res.limitations.is_empty());
    let notes = res.report_notes();
    assert!(notes.iter().any(|n| n.contains("baseline-dsp")));
    assert!(notes.len() > res.limitations.len());
}

/// Scenario: invalid input is rejected with an explanation.
#[test]
fn analyze_rejects_empty_or_too_short() {
    let err = analyze(&[], SR).expect_err("empty audio must error");
    assert!(format!("{err:?}").to_lowercase().contains("empty"));
    let short = tone(440.0, 0.3, 0.5);
    let err = analyze(&short, SR).expect_err("too-short audio must error");
    assert!(format!("{err:?}").to_lowercase().contains("short"));
}
