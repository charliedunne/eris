# Spec Delta: music-analysis

## Purpose

Defines the musical analysis capability available per track: song
structure, chords per section, key/tonality, modulations, and time
signature, computed locally with honest confidence reporting.

## ADDED Requirements

### Requirement: Per-track analysis on demand

The user SHALL be able to trigger musical analysis of any produced stem
or of the full mix from the per-track options menu. Analysis SHALL run
locally on the machine.

#### Scenario: Analyze a stem

- **WHEN** the user selects "Musical analysis" for a track
- **THEN** the analysis runs locally and its results are presented in the UI and recorded in the run report

### Requirement: Song structure segmentation

The analysis SHALL produce the overall song structure, identifying
sections such as verses, chorus, bridge, intro, and outro, with their
time ranges.

#### Scenario: Structure returned

- **WHEN** analysis completes on a track with repeated sections
- **THEN** the result lists the detected sections with labels and start/end times

### Requirement: Chord recognition

The analysis SHALL produce the chords for each section of the track.

#### Scenario: Chords per section

- **WHEN** analysis completes
- **THEN** the result contains a chord timeline (chord at each analyzed position) that can be grouped per detected section

### Requirement: Key and modulation detection

The analysis SHALL determine the key/tonality of the track and SHALL
report modulations when detected.

#### Scenario: Key detection

- **WHEN** analysis completes on a track in a clear key
- **THEN** the result states the detected key (tonality)

#### Scenario: Modulation reported as estimate

- **WHEN** modulations are detected (or not detected)
- **THEN** the result states them marked as estimates, with the limitation noted in the run report (no mature deterministic detector exists)

### Requirement: Time signature detection

The analysis SHALL report the time signature/meter used, marked as an
estimate when derived heuristically.

#### Scenario: Meter reported

- **WHEN** analysis completes
- **THEN** the result states the estimated time signature and whether it is heuristic-based

### Requirement: Honest quality reporting

Attributes produced by heuristic or baseline methods (rather than
validated models) SHALL be marked as estimates, and the run report SHALL
record the method and confidence limitations for each attribute.

#### Scenario: Baseline analysis disclosed

- **WHEN** an attribute is computed by the baseline DSP method
- **THEN** the UI and the report identify it as a baseline/estimate result with its limitations, without presenting it as model-grade certainty