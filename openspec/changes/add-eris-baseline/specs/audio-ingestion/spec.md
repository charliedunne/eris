# Spec Delta: audio-ingestion

## Purpose

Covers how audio enters the application: importing local music files or
downloading audio from internet links (e.g. YouTube) into a local working
copy that all processing operates on.

## ADDED Requirements

### Requirement: Local file import

The application SHALL import local audio files in typical music formats
(including at least `.mp3`, `.wav`, `.ogg`) and SHALL produce a local
working copy inside the workspace for processing.

#### Scenario: Import a supported file

- **WHEN** the user opens a local `.mp3`, `.wav`, or `.ogg` file
- **THEN** the application decodes it and makes a local working copy available for separation and analysis

#### Scenario: Unsupported format

- **WHEN** the user opens a file in a format the application cannot decode
- **THEN** the application reports the "incompatible format" error class and creates no working copy

### Requirement: Internet link ingestion

The application SHALL support ingesting audio from internet links (e.g.
YouTube links) by downloading the audio locally BEFORE any processing,
using an explicitly installed external tool.

#### Scenario: Download from a YouTube link

- **WHEN** the user provides a valid YouTube link and the external download tool is installed
- **THEN** the application downloads the audio into the workspace and only then proceeds to analysis/separation

#### Scenario: Download progress and cancellation

- **WHEN** a download is in progress
- **THEN** the application shows progress and allows the user to cancel it safely

### Requirement: External tool availability

The application SHALL NOT download or install the external tool silently.
When the tool is missing, it SHALL report a clear error with explicit
installation guidance.

#### Scenario: Download tool not installed

- **WHEN** the user provides an internet link and the external download tool is not installed
- **THEN** the application explains that the tool is required and how to install it explicitly, and processes nothing

### Requirement: Network failure handling

The application SHALL report network problems during download with the
"network path disconnected" error class.

#### Scenario: Network drops during download

- **WHEN** the network becomes unavailable while downloading
- **THEN** the application stops the download, reports the network-path-disconnected error, and leaves no corrupted partial file presented as valid

### Requirement: Processing only on local copies

All downstream operations (separation, analysis, export) SHALL operate
exclusively on local copies inside the workspace; no processing SHALL
require streaming from a remote source.

#### Scenario: Separate a downloaded track

- **WHEN** the user starts separation on an ingested internet link
- **THEN** the pipeline reads the local working copy only, and no network access occurs during processing