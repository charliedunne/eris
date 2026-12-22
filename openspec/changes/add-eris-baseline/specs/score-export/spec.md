# Spec Delta: score-export

## Purpose

Defines score (sheet music) generation: exporting the melody and/or
harmony of a track as notation-interchange files (MusicXML/MIDI) that
standard notation software can open. Built-in rendering is out of scope
for this baseline.

## ADDED Requirements

### Requirement: Score export for melody and/or harmony

The user SHALL be able to export a score of the melody and/or the
harmony of a track, produced from local transcription/analysis of the
audio.

#### Scenario: Export melody score

- **WHEN** the user requests a melody score export for a track
- **THEN** a notation file containing the transcribed melody is created inside the workspace

#### Scenario: Export harmony score

- **WHEN** the user requests a harmony score export
- **THEN** a notation file containing the transcribed harmony/chords is created inside the workspace

### Requirement: Standard interchange formats

Score exports SHALL be produced in standard formats (at least MusicXML
and/or MIDI) openable by common notation software.

#### Scenario: File opens in notation software

- **WHEN** an exported score file is opened by a standard notation application
- **THEN** the file is accepted as valid and displays the notation content

### Requirement: Honest transcription basis

Score exports SHALL be derived from real local transcription. When the
underlying transcription quality is low or uncertain, the export SHALL
be accompanied by a note (in the UI and the run report) stating the
limitation. No empty or fabricated score SHALL be produced when
transcription is unavailable.

#### Scenario: Transcription model unavailable

- **WHEN** the user requests a score export without a validated transcription model installed
- **THEN** the request is explained as unavailable and no file is produced

#### Scenario: Low-confidence transcription

- **WHEN** a score is exported from a low-confidence transcription
- **THEN** the export includes a limitation note in the run report