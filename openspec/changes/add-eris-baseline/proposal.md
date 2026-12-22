# Proposal

## Why

Pianists who want to play along with real songs have no private, offline
tool that separates a mix into usable stems, lets them control each stem
live, and tells them what the song is made of (structure, chords, key,
meter). Existing solutions are cloud services (privacy concerns, paid
APIs) or heavyweight studio tools. **eris** is an open-source (GPL-3.0),
fully local desktop application that separates music into stems with
verified local AI models, provides a live player/mixer, musical analysis,
MIDI and MusicXML export — built to run on modest PCs, Linux-first
(Ubuntu Studio), with Windows support.

## What Changes

This is the initial baseline of the project (greenfield repository). It
introduces:

- **Workspace model**: the user selects a working folder; every artifact
  the application writes (audio, stems, exports, analysis, models,
  caches, settings, logs) stays inside it. Nothing is ever written
  outside the workspace.
- **Audio ingestion**: import local music files (mp3/wav/ogg and other
  typical formats) or download audio from internet links (YouTube) via
  an explicitly installed external tool (yt-dlp). Processing always
  works on a local copy.
- **Model management with governance**: explicit, user-driven model
  installation; SHA-256 verification; provenance registry (origin,
  version, license — code vs weights separately —, author, capabilities);
  fail-closed verification; honest availability reporting (disabled
  options with explanations, never fake or silent tracks).
- **Stem separation**: multi-stage local AI pipeline producing the
  desired stem categories (vocals and sub-stems, drums and sub-stems,
  bass, guitar, piano/keys, etc., only where a real, verified model
  exists), with mandatory complement logic (`Other` stem, reconstruction
  fidelity, no duplicated material), progress (percentage + ETA) and
  safe cancellation.
- **Compute backends**: CPU always works; optional verified GPU
  acceleration with Auto/CPU/GPU selection, automatic fallback with
  clear explanations, memory pre-checks, segmentation of long tracks
  without continuity loss, and device-independent output (same sample
  rate, duration, alignment).
- **Player + mixer**: live playback with per-track volume and mute,
  export of the configured mix to a new audio file.
- **Musical analysis**: per-track structure (verse/chorus/bridge),
  chords, key/tonality, modulations, time signature.
- **Exports**: per-track audio export (mp3/wav/ogg), MIDI export, and
  MusicXML/MIDI score export for melody/harmony (built-in rendering is
  a later, separate feature).
- **UI**: minimalist, clean, elegant, professional, friendly design
  with visual personality and a user-editable color palette (Rust +
  Slint).
- **Observability**: rotating logs inside the workspace (per-user
  subfolder), strict privacy (no songs, credentials, or full private
  paths logged), distinct error messages for the defined failure
  classes, recovery without system restart, and per-run reports.
- **Build & release**: reproducible builds from source for Linux and
  Windows, GitHub Actions CI, fail-closed public builds (model
  verification), explicitly marked experimental builds, installer
  hashes and signing status reported per review cycle.

Out of scope for this baseline: macOS, live MIDI input, built-in score
rendering, commercialization of any kind (eris and its results are for
private, non-commercial use).

## Capabilities

### New Capabilities

- `workspace`: working-folder lifecycle, strict data containment,
  per-workspace state (settings, theme, models, caches), rotating
  per-user logs inside the workspace.
- `audio-ingestion`: local file import, YouTube download via external
  tool, decoding to a local working copy.
- `model-management`: model registry, explicit install, SHA-256
  verification, provenance/license metadata, fail-closed verification,
  capability-based availability reporting.
- `stem-separation`: multi-stage separation pipeline, category
  selection, complement logic, reconstruction fidelity, progress/ETA/
  cancellation, honest availability.
- `compute-backends`: CPU baseline, optional verified GPU acceleration,
  device detection/fallback, memory pre-checks, segmentation
  continuity, device-independent output.
- `player-mixer`: transport and live playback with per-track volume
  and mute.
- `export-stems`: audio export (mp3/wav/ogg), MIDI export, mix bounce
  honoring current mixer settings.
- `music-analysis`: structure, chords, key, modulation, time signature
  per track.
- `score-export`: MusicXML/MIDI export of melody and/or harmony.
- `app-ui`: workflow screens, minimalist/elegant design direction,
  editable color palette.
- `observability`: logging with rotation and privacy rules, distinct
  error taxonomy, recovery guarantees, per-run reports.
- `build-release`: source builds (Linux/Windows), CI, fail-closed
  public builds, experimental build marking, installer hashes/signing
  status reporting.

### Modified Capabilities

None — this is the initial baseline of a greenfield repository.

## Impact

- New repository content: Rust workspace (Slint UI, cpal audio,
  midi-ryu MIDI, ONNX Runtime inference via bindings), build system,
  GitHub Actions CI, GPL-3.0 license.
- External dependencies: yt-dlp (explicitly installed by the user, for
  YouTube ingestion only); optional GPU runtime packages distributed
  separately (never silently downloaded).
- AI models: selected from primary-source research (official repos,
  model cards, author publications, weights licenses); each registered
  with provenance and hash before use.
- No existing code or specs are affected (greenfield).