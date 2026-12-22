//! Musical analysis: baseline DSP results with honest estimation labels
//! (spec: music-analysis). Every attribute is an estimate; the method
//! and limitations are recorded for the run report.

use serde::{Deserialize, Serialize};

use eris_core::error::ErisError;

use crate::dsp;

/// Chord quality recognized by the baseline template matcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChordQuality {
    /// Major triad.
    Major,
    /// Minor triad.
    Minor,
}

/// A chord segment in the analysis timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordSegment {
    /// Start time (seconds).
    pub start_sec: f32,
    /// End time (seconds).
    pub end_sec: f32,
    /// Root pitch class (0 = C).
    pub root: u8,
    /// Chord quality.
    pub quality: ChordQuality,
    /// Template-match confidence in [0, 1].
    pub confidence: f32,
    /// Always true for the baseline (honest labeling).
    pub is_estimate: bool,
}

/// Musical mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Major.
    Major,
    /// Minor.
    Minor,
}

/// Key/tonality estimate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeyEstimate {
    /// Tonic pitch class (0 = C).
    pub tonic_class: u8,
    /// Mode.
    pub mode: Mode,
    /// Profile-correlation confidence in [0, 1].
    pub confidence: f32,
    /// Always true for the baseline (honest labeling).
    pub is_estimate: bool,
}

/// Time-signature estimate (heuristic).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeterEstimate {
    /// Beats per bar.
    pub beats_per_bar: u8,
    /// Note value counted per bar (4 = quarter note).
    pub beat_type: u8,
    /// Always true for the baseline (honest labeling).
    pub is_heuristic: bool,
}

/// Heuristic song-section label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionLabel {
    /// Opening section.
    Intro,
    /// Main repeated verse section.
    Verse,
    /// Most-repeated (chorus-like) section.
    Chorus,
    /// Unique contrasting middle section.
    Bridge,
    /// Closing section.
    Outro,
    /// Unclassified section.
    Other,
}

impl SectionLabel {
    /// Lower-case display name.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            SectionLabel::Intro => "intro",
            SectionLabel::Verse => "verse",
            SectionLabel::Chorus => "chorus",
            SectionLabel::Bridge => "bridge",
            SectionLabel::Outro => "outro",
            SectionLabel::Other => "section",
        }
    }
}

/// A detected song section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// Heuristic label.
    pub label: SectionLabel,
    /// Start time (seconds).
    pub start_sec: f32,
    /// End time (seconds).
    pub end_sec: f32,
    /// Always true for the baseline (honest labeling).
    pub is_estimate: bool,
}

/// A detected modulation (key change), marked as an estimate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Modulation {
    /// Time of the key change (seconds).
    pub at_sec: f32,
    /// Key before the change.
    pub from: KeyEstimate,
    /// Key after the change.
    pub to: KeyEstimate,
    /// Always true (no mature deterministic detector exists).
    pub is_estimate: bool,
}

/// The full analysis result for one track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisResult {
    /// Method identifier (honest labeling): `"baseline-dsp"`.
    pub method: &'static str,
    /// Track duration (seconds).
    pub duration_sec: f32,
    /// Estimated tempo (BPM).
    pub tempo_bpm: f32,
    /// Beat positions (seconds).
    pub beats: Vec<f32>,
    /// Downbeat positions (seconds).
    pub downbeats: Vec<f32>,
    /// Meter estimate.
    pub meter: MeterEstimate,
    /// Global key estimate.
    pub key: KeyEstimate,
    /// Chord timeline.
    pub chords: Vec<ChordSegment>,
    /// Song structure sections.
    pub sections: Vec<Section>,
    /// Detected modulations (estimates).
    pub modulations: Vec<Modulation>,
    /// Method limitations (recorded in the run report).
    pub limitations: Vec<String>,
}

impl AnalysisResult {
    /// Notes for the run report: the method plus every limitation, so
    /// the UI and reports present baseline results as estimates.
    #[must_use]
    pub fn report_notes(&self) -> Vec<String> {
        let mut notes = vec![format!("method: {} (baseline DSP estimates)", self.method)];
        notes.extend(self.limitations.iter().cloned());
        notes
    }
}

/// Minimum analysis duration (seconds).
const MIN_DURATION_SEC: f32 = 1.0;
/// Chord window length (seconds).
const CHORD_WINDOW_SEC: f32 = 0.5;
/// Chord hop (seconds).
const CHORD_HOP_SEC: f32 = 0.25;
/// Minimum cosine score to accept a chord match.
const CHORD_MIN_SCORE: f32 = 0.45;

/// Krumhansl-Schmuckler key profiles (canonical; major C-referenced,
/// minor A-referenced — rotation is relative per tonic).
const KK_MAJOR: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const KK_MINOR: [f32; 12] = [
    6.33, 2.58, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Analyzes a mono track: beats, tempo, meter, key, chords, structure,
/// and modulations — all baseline DSP estimates with honest labeling.
///
/// # Errors
///
/// Returns [`ErisError::IncompatibleFormat`] for empty or too-short
/// audio (< 1 s).
pub fn analyze(samples: &[f32], sample_rate: u32) -> Result<AnalysisResult, ErisError> {
    if samples.is_empty() {
        return Err(ErisError::IncompatibleFormat {
            detail: "cannot analyze empty audio".to_string(),
        });
    }
    let duration = samples.len() as f32 / sample_rate as f32;
    if duration < MIN_DURATION_SEC {
        return Err(ErisError::IncompatibleFormat {
            detail: format!("audio too short to analyze ({duration:.2}s < {MIN_DURATION_SEC}s)"),
        });
    }

    let fps = sample_rate as f32 / dsp::HOP as f32;
    let chroma_fps = sample_rate as f32 / dsp::CHROMA_HOP as f32;
    let envelope = dsp::onset_envelope(samples);
    let tempo = dsp::estimate_tempo(&envelope, sample_rate);
    let beats = dsp::beat_positions(&envelope, sample_rate, tempo);
    let (beats_per_bar, downbeats) = meter_and_downbeats(&envelope, fps, &beats);
    let chroma = dsp::chroma_frames(samples, sample_rate);

    // Global key from the mean chroma.
    let mean_chroma = mean_chroma_over(&chroma, 0, chroma.len());
    let key = detect_key(&mean_chroma);

    // Chord timeline.
    let chords = chord_timeline(&chroma, chroma_fps);

    // Structure segmentation via novelty peaks.
    let nov_window = (0.75 * fps) as usize;
    let novelty = dsp::novelty(&envelope, nov_window);
    let boundaries = find_boundaries(&novelty, fps, duration);
    let mut sections = build_sections(&boundaries);
    label_sections(&mut sections, &chroma, chroma_fps);

    // Modulations: per-section key changes (heuristic estimate).
    let modulations = detect_modulations(&sections, &chroma, chroma_fps);

    let limitations = vec![
        "Tempo and beats: baseline autocorrelation estimate; octave errors are possible."
            .to_string(),
        "Chords: triad template matching (major/minor only); no seventh/chord-tone modeling."
            .to_string(),
        "Key: Krumhansl-Schmuckler profile correlation; relative-key ambiguity is possible."
            .to_string(),
        "Modulation: heuristic windowed key changes; no mature deterministic modulation \
         detector exists."
            .to_string(),
        "Meter: heuristic from accent periodicity; not a notation-grade detector.".to_string(),
        "Section labels (verse/chorus/bridge/intro/outro): heuristic from repetition \
         structure."
            .to_string(),
    ];

    Ok(AnalysisResult {
        method: "baseline-dsp",
        duration_sec: duration,
        tempo_bpm: tempo,
        beats,
        downbeats,
        meter: MeterEstimate {
            beats_per_bar,
            beat_type: 4,
            is_heuristic: true,
        },
        key,
        chords,
        sections,
        modulations,
        limitations,
    })
}

/// Mean chroma over frames `[lo, hi)`.
fn mean_chroma_over(chroma: &[[f32; 12]], lo: usize, hi: usize) -> [f32; 12] {
    let mut out = [0.0f32; 12];
    if hi <= lo || chroma.is_empty() {
        return out;
    }
    let hi = hi.min(chroma.len());
    for c in &chroma[lo..hi] {
        for i in 0..12 {
            out[i] += c[i];
        }
    }
    let n = (hi - lo) as f32;
    for v in out.iter_mut() {
        *v /= n;
    }
    out
}

/// Cosine similarity between two 12-bin vectors.
fn cosine(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for i in 0..12 {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na > 0.0 && nb > 0.0 {
        (dot / (na.sqrt() * nb.sqrt())).max(0.0)
    } else {
        0.0
    }
}

/// Key detection: best Krumhansl-Schmuckler profile correlation over
/// all (tonic, mode) combinations.
fn detect_key(chroma: &[f32; 12]) -> KeyEstimate {
    let mut best = KeyEstimate {
        tonic_class: 0,
        mode: Mode::Major,
        confidence: 0.0,
        is_estimate: true,
    };
    let mut best_score = f32::MIN;
    for (mode, profile) in [(Mode::Major, KK_MAJOR), (Mode::Minor, KK_MINOR)] {
        for tonic in 0..12u8 {
            let mut dot = 0.0;
            let mut pp = 0.0;
            let mut cc = 0.0;
            for pc in 0..12usize {
                // Profile indexed relative to the candidate tonic.
                let w = profile[(pc + 12 - tonic as usize) % 12];
                let c = chroma[pc];
                dot += w * c;
                pp += w * w;
                cc += c * c;
            }
            let score = if pp > 0.0 && cc > 0.0 {
                dot / (pp.sqrt() * cc.sqrt())
            } else {
                0.0
            };
            if score > best_score {
                best_score = score;
                best = KeyEstimate {
                    tonic_class: tonic,
                    mode,
                    confidence: score,
                    is_estimate: true,
                };
            }
        }
    }
    best
}

/// Cosine similarity between a chroma vector and a triad template.
fn chord_similarity(c: &[f32; 12], root: u8, quality: ChordQuality) -> f32 {
    let mut dot = 0.0;
    let mut tt = 0.0;
    let mut cc = 0.0;
    for (pc, &cv) in c.iter().enumerate() {
        let interval = (pc + 12 - root as usize) % 12;
        let w = match (quality, interval) {
            (_, 0) | (_, 7) => 1.0,
            (ChordQuality::Major, 4) | (ChordQuality::Minor, 3) => 1.0,
            _ => 0.0,
        };
        dot += w * cv;
        tt += w * w;
        cc += cv * cv;
    }
    if tt > 0.0 && cc > 0.0 {
        (dot / (tt.sqrt() * cc.sqrt())).max(0.0)
    } else {
        0.0
    }
}

/// Best (root, quality, score) match for a chroma vector.
fn best_chord_match(c: &[f32; 12]) -> (u8, ChordQuality, f32) {
    let mut best = (0u8, ChordQuality::Major, 0.0f32);
    for root in 0..12u8 {
        for quality in [ChordQuality::Major, ChordQuality::Minor] {
            let score = chord_similarity(c, root, quality);
            if score > best.2 {
                best = (root, quality, score);
            }
        }
    }
    best
}

/// Chord timeline: per-window template matching, grouped into segments.
fn chord_timeline(chroma: &[[f32; 12]], fps: f32) -> Vec<ChordSegment> {
    let win = (CHORD_WINDOW_SEC * fps) as usize;
    let hop = (CHORD_HOP_SEC * fps) as usize;
    if win == 0 || hop == 0 || chroma.len() < win {
        return Vec::new();
    }
    // Per-window best match.
    let mut matches: Vec<Option<(u8, ChordQuality, f32)>> = Vec::new();
    let mut start = 0usize;
    while start + win <= chroma.len() {
        let c = mean_chroma_over(chroma, start, start + win);
        let (root, quality, score) = best_chord_match(&c);
        matches.push(if score >= CHORD_MIN_SCORE {
            Some((root, quality, score))
        } else {
            None
        });
        start += hop;
    }
    // Group consecutive equal matches into segments.
    let mut out: Vec<ChordSegment> = Vec::new();
    let mut i = 0usize;
    while i < matches.len() {
        let Some((root, quality, score)) = matches[i] else {
            i += 1;
            continue;
        };
        let mut j = i;
        let mut conf_sum = score;
        while j + 1 < matches.len()
            && matches[j + 1].is_some_and(|(r, q, _)| r == root && q == quality)
        {
            j += 1;
            conf_sum += matches[j].expect("checked").2;
        }
        let seg_start = (i as f32 * hop as f32) / fps;
        let seg_end = ((j as f32 * hop as f32) + win as f32) / fps;
        if seg_end - seg_start >= 0.3 {
            out.push(ChordSegment {
                start_sec: seg_start,
                end_sec: seg_end,
                root,
                quality,
                confidence: conf_sum / (j - i + 1) as f32,
                is_estimate: true,
            });
        }
        i = j + 1;
    }
    out
}

/// Section boundaries from novelty peaks: threshold (mean + 0.5 sigma),
/// 1 s minimum spacing (strongest first), merge segments < 1 s.
fn find_boundaries(novelty: &[f32], fps: f32, duration: f32) -> Vec<f32> {
    if novelty.len() < 8 {
        return vec![0.0, duration];
    }
    let mean = novelty.iter().sum::<f32>() / novelty.len() as f32;
    let var = novelty.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / novelty.len() as f32;
    let thresh = mean + 0.5 * var.sqrt();
    let min_dist = fps as usize; // 1 s minimum spacing.

    // Local maxima above the threshold.
    let mut peaks: Vec<(usize, f32)> = Vec::new();
    for i in 2..novelty.len() - 2 {
        if novelty[i] >= thresh
            && novelty[i] >= novelty[i - 1]
            && novelty[i] >= novelty[i + 1]
            && novelty[i] >= novelty[i - 2]
            && novelty[i] >= novelty[i + 2]
        {
            peaks.push((i, novelty[i]));
        }
    }
    // Greedy min-distance selection (strongest first).
    peaks.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<usize> = Vec::new();
    for (idx, _) in peaks {
        if chosen.iter().all(|&c| c.abs_diff(idx) >= min_dist) {
            chosen.push(idx);
        }
    }
    chosen.sort_unstable();

    // Assemble boundary times and merge too-close ones.
    let mut bounds: Vec<f32> = vec![0.0];
    for &c in &chosen {
        bounds.push(c as f32 / fps);
    }
    bounds.push(duration);
    let mut merged: Vec<f32> = vec![bounds[0]];
    for &b in &bounds[1..bounds.len() - 1] {
        if b - *merged.last().expect("non-empty") < 1.0 {
            continue;
        }
        merged.push(b);
    }
    merged.push(duration);
    merged
}

/// Builds unlabeled sections from boundary times.
fn build_sections(boundaries: &[f32]) -> Vec<Section> {
    boundaries
        .windows(2)
        .map(|w| Section {
            label: SectionLabel::Other,
            start_sec: w[0],
            end_sec: w[1],
            is_estimate: true,
        })
        .collect()
}

/// Heuristic section labels from repetition structure:
/// - first/last short section -> intro/outro
/// - sections similar to the longest -> chorus
/// - unique middle section -> bridge; the rest -> verse
fn label_sections(sections: &mut [Section], chroma: &[[f32; 12]], fps: f32) {
    if sections.is_empty() {
        return;
    }
    let total: f32 = sections.iter().map(|s| s.end_sec - s.start_sec).sum();
    let sec_chroma: Vec<[f32; 12]> = sections
        .iter()
        .map(|s| {
            let lo = (s.start_sec * fps) as usize;
            let hi = ((s.end_sec * fps) as usize).min(chroma.len());
            mean_chroma_over(chroma, lo, hi)
        })
        .collect();
    let longest = sections
        .iter()
        .enumerate()
        .map(|(i, s)| (i, s.end_sec - s.start_sec))
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(0);

    let n_sections = sections.len();
    for (i, s) in sections.iter_mut().enumerate() {
        let dur = s.end_sec - s.start_sec;
        if i == 0 && dur < 0.12 * total {
            s.label = SectionLabel::Intro;
            continue;
        }
        if i == n_sections - 1 && dur < 0.12 * total {
            s.label = SectionLabel::Outro;
            continue;
        }
        if i != longest && cosine(&sec_chroma[i], &sec_chroma[longest]) >= 0.85 {
            s.label = SectionLabel::Chorus;
            continue;
        }
        let unique = sec_chroma
            .iter()
            .enumerate()
            .all(|(j, c)| j == i || cosine(c, &sec_chroma[i]) < 0.5);
        s.label = if unique && n_sections > 2 {
            SectionLabel::Bridge
        } else {
            SectionLabel::Verse
        };
    }
}

/// Meter and downbeats: beats-per-bar from accent periodicity
/// (autocorrelation of the per-beat onset energy), downbeat phase from
/// the strongest beat-index residue.
fn meter_and_downbeats(envelope: &[f32], onset_fps: f32, beats: &[f32]) -> (u8, Vec<f32>) {
    if beats.len() < 4 {
        return (4, Vec::new());
    }
    // Per-beat onset energy (fractional frames interpolated).
    let energies: Vec<f32> = beats
        .iter()
        .map(|&t| {
            let pos = t * onset_fps;
            let i = pos as usize;
            if i + 1 < envelope.len() {
                let f = pos - i as f32;
                (1.0 - f) * envelope[i] + f * envelope[i + 1]
            } else {
                envelope[i.min(envelope.len() - 1)]
            }
        })
        .collect();

    // Beats per bar: strongest autocorrelation peak at 2..=7 beats.
    let mut best_b = 4u8;
    let mut best_r = -1.0f32;
    for b in 2u8..=7 {
        let r = autocorr_u32(&energies, b as usize);
        if r > best_r {
            best_r = r;
            best_b = b;
        }
    }
    if best_r < 0.6 {
        // Weak accent structure: default to common time (still heuristic).
        best_b = 4;
    }

    // Downbeat phase: residue class with the highest accumulated energy.
    let mut best_r_residue = 0usize;
    let mut best_score = f32::MIN;
    for r in 0..best_b as usize {
        let score: f32 = energies.iter().skip(r).step_by(best_b as usize).sum();
        if score > best_score {
            best_score = score;
            best_r_residue = r;
        }
    }
    let downbeats: Vec<f32> = beats
        .iter()
        .enumerate()
        .filter(|(i, _)| i % best_b as usize == best_r_residue)
        .map(|(_, &t)| t)
        .collect();
    (best_b, downbeats)
}

/// Integer-lag autocorrelation of a non-negative sequence.
fn autocorr_u32(seq: &[f32], lag: usize) -> f32 {
    if seq.len() < lag + 4 {
        return 0.0;
    }
    let mut acc = 0.0f64;
    let mut ea = 0.0f64;
    let mut eb = 0.0f64;
    for i in 0..seq.len() - lag {
        let a = seq[i] as f64;
        let b = seq[i + lag] as f64;
        acc += a * b;
        ea += a * a;
        eb += b * b;
    }
    if ea <= 0.0 || eb <= 0.0 {
        0.0
    } else {
        (acc / (ea.sqrt() * eb.sqrt())).max(0.0) as f32
    }
}

/// Modulation detection: key per section; consecutive key changes are
/// reported (always marked as estimates).
fn detect_modulations(sections: &[Section], chroma: &[[f32; 12]], fps: f32) -> Vec<Modulation> {
    let mut out = Vec::new();
    let mut prev: Option<KeyEstimate> = None;
    for s in sections {
        let lo = (s.start_sec * fps) as usize;
        let hi = ((s.end_sec * fps) as usize).min(chroma.len());
        let c = mean_chroma_over(chroma, lo, hi);
        let k = detect_key(&c);
        if let Some(p) = prev
            && (p.tonic_class != k.tonic_class || p.mode != k.mode)
        {
            out.push(Modulation {
                at_sec: s.start_sec,
                from: p,
                to: k,
                is_estimate: true,
            });
        }
        prev = Some(k);
    }
    out
}
