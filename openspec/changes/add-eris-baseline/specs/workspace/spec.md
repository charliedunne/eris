# Spec Delta: workspace

## Purpose

Defines how the application scopes all of its activity to a user-selected
working folder and enforces strict data containment: nothing is ever
written outside that folder.

## ADDED Requirements

### Requirement: Working folder selection

The application SHALL require the user to select a working folder before
any processing can occur, and SHALL associate all run state (inputs,
stems, exports, analysis, settings, models, logs) with that folder.

#### Scenario: First launch without a workspace

- **WHEN** the user starts the application without having selected a working folder
- **THEN** the application prompts for a working folder selection and performs no processing

#### Scenario: Valid folder selected

- **WHEN** the user selects an existing writable folder
- **THEN** the application initializes the workspace state inside it and becomes ready for ingestion

### Requirement: Strict data containment

The application SHALL NOT write any information outside the selected
working directory. This includes audio, stems, exports, MIDI files,
analysis results, caches, temporary files, settings, theme/palette
configuration, installed AI models, and logs.

#### Scenario: No writes outside the workspace

- **WHEN** any application operation runs (import, separation, export, analysis, logging)
- **THEN** all files it creates are located inside the selected working directory

#### Scenario: Separation creates temporary files

- **WHEN** a long track is processed in segments
- **THEN** every intermediate/temporary file is created inside the working directory and cleaned up after the run

### Requirement: Per-workspace state

The application SHALL store its settings, color palette/theme
configuration, model registry, and caches inside the working directory,
so that a workspace carries its own state.

#### Scenario: State survives restart

- **WHEN** the application is restarted with the same working folder
- **THEN** settings, theme, installed models, and registry metadata are loaded from that folder

#### Scenario: Opening a different workspace

- **WHEN** the user selects a different working folder
- **THEN** the application loads the state associated with that folder and does not mix it with the previous one

### Requirement: Unwritable workspace handling

The application SHALL refuse to operate on a folder that cannot be
written to, and SHALL report it with the "permission denied" error class.

#### Scenario: Read-only folder selected

- **WHEN** the user selects a folder without write permission
- **THEN** the application reports the permission-denied error and does not proceed