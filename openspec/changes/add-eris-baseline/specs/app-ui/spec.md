# Spec Delta: app-ui

## Purpose

Defines the user interface: the end-to-end workflow screens, the design
direction (minimalist, clean, elegant, professional, friendly, with
visual personality), and the user-editable color palette.

## ADDED Requirements

### Requirement: End-to-end workflow screens

The UI SHALL guide the user through the complete workflow in order:
workspace selection, input provision (file or link), detected-track
selection, START with progress, player with mixer, per-track options
menus, and exports.

#### Scenario: New user flow

- **WHEN** a new user starts the application
- **THEN** each workflow step is reachable in order and no step requires knowledge of internal model dependencies

### Requirement: Progress and cancellation UI

During processing the UI SHALL display a percentage bar and ETA, and
SHALL provide a cancel control that is available at any moment.

#### Scenario: Cancel button available

- **WHEN** a separation or analysis run is in progress
- **THEN** the cancel control is visible and enabled, and activating it stops the run safely

### Requirement: Per-track options menu

Each track in the player/mixer view SHALL have a dropdown menu with at
least: export to audio (format choice), export to MIDI, and musical
analysis.

#### Scenario: Open track menu

- **WHEN** the user opens a track's options menu
- **THEN** the export-audio, export-MIDI, and analysis options are listed, with unavailable options disabled and explained

### Requirement: Mix export option

The UI SHALL provide an option to export the configured mix (current
volume/mute settings) to a new audio file.

#### Scenario: Bounce from the UI

- **WHEN** the user chooses the mix export option
- **THEN** the configured mix is rendered to a new audio file inside the workspace

### Requirement: Design direction

The UI SHALL follow the approved design direction: minimalist, clean,
elegant, professional, friendly, with a distinct visual personality.
The design SHALL be documented so future screens remain consistent.

#### Scenario: Design review

- **WHEN** a new screen is added
- **THEN** it conforms to the documented design direction (spacing, typography, color usage, iconography) rather than introducing ad-hoc styling

### Requirement: Editable color palette

The user SHALL be able to edit the application's color palette (theme),
and the palette configuration SHALL persist inside the workspace.

#### Scenario: Customize colors

- **WHEN** the user edits the color palette in settings
- **THEN** the UI reflects the new palette immediately and restores it on the next launch in the same workspace

#### Scenario: Reset palette

- **WHEN** the user resets the palette to defaults
- **THEN** the application restores the shipped default palette

### Requirement: Disabled options explained

Whenever an option is disabled (unavailable model, missing tool,
unsupported operation), the UI SHALL explain why, inline or via
tooltip.

#### Scenario: Tooltip on disabled category

- **WHEN** the user hovers or focuses a disabled stem category
- **THEN** an explanation of why it is unavailable is shown