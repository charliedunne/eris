# Spec Delta: export-stems

## Purpose

Defines per-stem export options: audio files in common formats, MIDI
export, and bouncing the configured mix (with current volume/mute
settings) to a new audio file.

## ADDED Requirements

### Requirement: Per-track audio export

Each stem SHALL be exportable to audio files in common formats
(including at least `.wav`, `.mp3`, `.ogg`), written inside the
workspace.

#### Scenario: Export a stem to WAV

- **WHEN** the user exports a stem to `.wav`
- **THEN** a WAV file containing exactly that stem is created inside the workspace

#### Scenario: Export to a different format

- **WHEN** the user chooses `.mp3` or `.ogg` for a stem export
- **THEN** the stem is encoded in the chosen format and saved inside the workspace

### Requirement: Per-track MIDI export

Each stem SHALL be exportable to MIDI via local transcription, written
inside the workspace. MIDI export SHALL operate only on stems for which
a validated transcription model exists.

#### Scenario: Export the piano stem to MIDI

- **WHEN** the user exports a piano stem to MIDI and a validated transcription model is installed
- **THEN** a MIDI file representing the transcribed notes is created inside the workspace

#### Scenario: No transcription model available

- **WHEN** the user requests MIDI export for a stem without a validated transcription model
- **THEN** the option is explained as unavailable and no empty or fake MIDI file is produced

### Requirement: Configured mix bounce

The application SHALL provide an option to export the configured mix —
honoring the current per-track volume and mute settings — to a new audio
file inside the workspace.

#### Scenario: Bounce with a muted stem

- **WHEN** the user bounces the mix while one stem is muted and others have adjusted volumes
- **THEN** the resulting audio file reflects those settings (muted stem absent/inaudible, others at their configured levels)

### Requirement: Export destination containment

All exported files SHALL be created inside the working directory.

#### Scenario: Export location

- **WHEN** any export completes
- **THEN** the output file is inside the selected workspace

### Requirement: File-locked export handling

When a target file is locked by another application, the export SHALL
fail with the "file locked by another application" error class and SHALL
not overwrite or corrupt the existing file.

#### Scenario: Target file locked

- **WHEN** the user exports to a file currently locked by another application
- **THEN** the application reports the file-locked error and leaves the existing file untouched