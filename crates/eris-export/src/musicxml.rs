//! MusicXML score export (melody and/or harmony).
//!
//! Produces minimal but well-formed MusicXML (score-partwise) documents
//! openable by standard notation software. Built-in rendering is out of
//! scope (later feature); limitation notes are embedded for honest,
//! low-confidence exports (spec: score-export).

use std::path::PathBuf;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::encoder;

/// A melody note in score coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreNote {
    /// MIDI pitch.
    pub pitch: u8,
    /// Start position in beats.
    pub start_beat: u32,
    /// Duration in beats.
    pub duration_beats: u32,
}

/// A harmony (chord) event in score coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordEvent {
    /// Root MIDI pitch.
    pub root_pitch: u8,
    /// Chord quality as a MusicXML `<kind>` text (e.g. "major").
    pub quality: String,
    /// Start position in beats.
    pub start_beat: u32,
    /// Duration in beats.
    pub duration_beats: u32,
}

/// Input for a score export.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreInput {
    /// Score title.
    pub title: String,
    /// Melody notes.
    pub melody: Vec<ScoreNote>,
    /// Harmony events.
    pub harmony: Vec<ChordEvent>,
    /// Transcription confidence in [0, 1].
    pub confidence: f32,
    /// Caller-provided limitation notes (recorded verbatim).
    pub limitations: Vec<String>,
}

/// Confidence below this threshold marks the score as low-confidence.
pub const LOW_CONFIDENCE_THRESHOLD: f32 = 0.7;

/// Returns the limitation notes for a score export (empty when the
/// transcription is confident and no limitations were provided).
#[must_use]
pub fn limitation_notes(input: &ScoreInput) -> Vec<String> {
    let mut out = input.limitations.clone();
    if input.confidence < LOW_CONFIDENCE_THRESHOLD {
        out.push(format!(
            "Low-confidence transcription (confidence {:.2}): notation is an estimate.",
            input.confidence
        ));
    }
    out
}

/// Escapes XML text content.
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Maps a MIDI pitch to (step, alter, octave) for MusicXML.
fn pitch_parts(pitch: u8) -> (&'static str, i8, u8) {
    const STEPS: [(&str, i8); 12] = [
        ("C", 0),
        ("C", 1),
        ("D", 0),
        ("D", 1),
        ("E", 0),
        ("F", 0),
        ("F", 1),
        ("G", 0),
        ("G", 1),
        ("A", 0),
        ("A", 1),
        ("B", 0),
    ];
    let pc = pitch % 12;
    let octave = pitch / 12; // MIDI 60 = C4
    let (step, alter) = STEPS[pc as usize];
    (step, alter, octave)
}

/// Writes the MusicXML document for the input.
///
/// Baseline layout: a single measure per part (measure splitting by
/// time signature is a later refinement); harmony as `<harmony>`
/// elements; limitation notes as `<credit>` entries.
///
/// # Errors
///
/// Returns [`ErisError::IncompatibleFormat`] for invalid inputs (e.g.
/// pitches outside the MIDI range).
pub fn write_musicxml(input: &ScoreInput) -> Result<String, ErisError> {
    if input.melody.iter().any(|n| n.pitch > 127)
        || input.harmony.iter().any(|c| c.root_pitch > 127)
    {
        return Err(ErisError::IncompatibleFormat {
            detail: "pitch out of MIDI range (0-127)".to_string(),
        });
    }

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<score-partwise version=\"4.0\">\n");
    out.push_str("  <work>\n");
    out.push_str(&format!(
        "    <work-title>{}</work-title>\n",
        escape_xml(&input.title)
    ));
    out.push_str("  </work>\n");
    out.push_str("  <part-list>\n");
    out.push_str("    <score-part id=\"P1\"><part-name>Melody</part-name></score-part>\n");
    out.push_str("    <score-part id=\"P2\"><part-name>Harmony</part-name></score-part>\n");
    out.push_str("  </part-list>\n");

    // Melody part.
    out.push_str("  <part id=\"P1\">\n    <measure number=\"1\">\n");
    out.push_str(
        "      <attributes>\n        <divisions>1</divisions>\n        <key><fifths>0</fifths></key>\n        <time><beats>4</beats><beat-type>4</beat-type></time>\n        <clef><sign>G</sign><line>2</line></clef>\n      </attributes>\n",
    );
    for note in &input.melody {
        let (step, alter, octave) = pitch_parts(note.pitch);
        out.push_str("      <note>\n");
        out.push_str(&format!(
            "        <pitch><step>{step}</step><alter>{alter}</alter><octave>{octave}</octave></pitch>\n"
        ));
        out.push_str(&format!(
            "        <duration>{}</duration>\n",
            note.duration_beats.max(1)
        ));
        out.push_str("      </note>\n");
    }
    for limitation in limitation_notes(input) {
        out.push_str(&format!(
            "      <credit><credit-words>{}</credit-words></credit>\n",
            escape_xml(&limitation)
        ));
    }
    out.push_str("    </measure>\n  </part>\n");

    // Harmony part.
    out.push_str("  <part id=\"P2\">\n    <measure number=\"1\">\n");
    out.push_str(
        "      <attributes>\n        <divisions>1</divisions>\n        <key><fifths>0</fifths></key>\n        <time><beats>4</beats><beat-type>4</beat-type></time>\n      </attributes>\n",
    );
    for chord in &input.harmony {
        let (step, alter, octave) = pitch_parts(chord.root_pitch);
        out.push_str("      <harmony>\n");
        out.push_str(&format!(
            "        <root><root-step>{step}</root-step><root-alter>{alter}</root-alter><root-octave>{octave}</root-octave></root>\n"
        ));
        out.push_str(&format!(
            "        <kind>{}</kind>\n",
            escape_xml(&chord.quality)
        ));
        out.push_str(&format!(
            "        <duration>{}</duration>\n",
            chord.duration_beats.max(1)
        ));
        out.push_str("      </harmony>\n");
    }
    out.push_str("    </measure>\n  </part>\n");
    out.push_str("</score-partwise>\n");
    Ok(out)
}

/// Exports the score as a MusicXML file inside the workspace.
///
/// # Errors
///
/// Propagates [`write_musicxml`] errors and file write errors
/// (file-locked / permission classes).
pub fn export_musicxml(
    ws: &Workspace,
    name: &str,
    input: &ScoreInput,
) -> Result<PathBuf, ErisError> {
    let xml = write_musicxml(input)?;
    let rel = std::path::Path::new("exports").join(format!("{name}.musicxml"));
    let target = ws.resolve_inside(&rel)?;
    encoder::write_locked(&target, xml.as_bytes())?;
    Ok(target)
}
