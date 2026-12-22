# Design

## Context

See proposal.md — Why. Greenfield repository; no existing code or specs.
Constraints that shape this design (from the requirements baseline):

- Native application, performance-first, must run on modest PCs.
- Linux-first (Ubuntu Studio), Windows-compatible; macOS out of scope.
- Strict data containment: nothing written outside the user-selected
  working directory (including logs, settings, models, caches).
- Model governance: explicit install, SHA-256, provenance registry
  (code vs weights licenses separately), fail-closed verification.
- Integrity rule: never fake options, never silent placeholder files;
  complement ("Other") logic with reconstruction fidelity.
- Verification-driven workflow: requirement → test → implement →
  verify (see MANIFEST work/verification plan; tasks.md follows it).
- Project license: GPL-3.0 (all selected dependencies are permissive,
  hence compatible).

## Goals / Non-Goals

**Goals:**

- A working baseline of the full workflow: workspace → ingestion →
  model management → separation → player/mixer → exports → analysis →
  reports, with CI and fail-closed build governance.
- An architecture where new models (including blocked NC/PyTorch-only
  ones) can be connected later without redesign.
- Test suites derived from spec scenarios, runnable in CI on Linux and
  Windows.

**Non-Goals (design-level boundaries):**

- No plugin system, no scripting, no cloud features.
- No built-in score rendering (export-only this cycle).
- No live MIDI input.
- No GPU runtime bundling (optional packages only).
- No commercial distribution paths.

## Decisions

### D1. Language and UI: Rust + Slint

Single compiled language for core, audio, inference glue, and UI.
Slint provides a lightweight native-rendered declarative UI with
first-class theming (needed for the editable palette), and is
GPL-3.0-compatible (eris is GPL-3.0, so no conflict).

Alternatives considered:
- C++ + Qt: mature but heavier toolchain and dual-language complexity.
- C++ + JUCE: audio-industry standard, but GPL forces the whole app
  anyway and its UI framework makes the minimalist/personality design
  direction harder; audio needs here (stem mixing, playback) are simple
  enough for cpal.
- Electron/Tauri: excluded by the native requirement and the modest-PC
  performance constraint.

### D2. Audio: cpal + custom stem mixer

cpal provides low-latency I/O across ALSA/PulseAudio/PipeWire/JACK
(Linux) and WASAPI (Windows). A custom real-time mixer sums active stems
with per-track linear gain and mute; stems are pre-decoded to memory
(workspace-sized) and mixed in the audio callback. This keeps latency
predictable for live play-along and avoids pulling a full audio
framework.

Alternatives considered: JUCE (rejected with D1), rodio (mixing model
not suited to synchronized multi-stem playback with live gain changes),
GStreamer (heavy, complex threading model for our simple need).

### D3. MIDI: midi-ryu

Pure-Rust MIDI parsing/writing for MIDI export (no live input this
baseline). Alternatives: midir (I/O-focused, less convenient for file
generation), rustymidi (less maintained).

### D4. Inference: ONNX Runtime via `ort`

One runtime for separation and transcription models. CPU execution
provider is the baseline (int8 variants for modest hardware); CUDA /
DirectML providers are OPTIONAL packages, enabled only per verified
model+quality (spec: compute-backends). STFT/iSTFT run outside the
graph, following the MSS_ONNX_TensorRT export pattern (opset 17, fixed
chunk length).

Alternatives considered:
- stems.cpp (ggml): attractive native option, but a C++ dependency and
  a separate model ecosystem; ORT covers the MDX-Net ONNX zoo plus
  transcription models in one runtime.
- demix-rs (Candle): pure Rust but limited to the BS-RoFormer family.
- PyTorch sidecar: rejected — heavy, non-native, contradicts the
  performance and native constraints.

### D5. Baseline model set (registry-driven)

Registered at baseline (subject to license verification at
implementation time):

- Vocals: KimberleyJSN Mel-Band RoFormer (MIT weights).
- 4-stem base: SCNet int8 ONNX (~40 MB; MUSDB-ckpt ambiguity recorded
  in the registry; acceptable for private use, flagged).
- Transcription: Spotify Basic Pitch (Apache-2.0, ONNX) + Kong piano
  CRNN (CC BY 4.0 weights; MAESTRO training-data caveat recorded).

Everything else (drum sub-stems, lead/backing vocals, acoustic vs
electric guitar, vocal effects) is disabled + explained until a
validated model exists. NC models are supported by the registry for
explicit private-use installs; PyTorch-only NC models (LarsNet, madmom,
DeFormer) remain "blocked-ready": the adapter interface accepts them if
an ONNX export or a future optional sidecar appears.

### D6. Architecture: workspace-centric Rust crates

One cargo workspace, crates mirroring capabilities:

- `eris-core`: workspace model, job engine, typed error taxonomy,
  config/theme persistence (all under `<workspace>/.eris/`).
- `eris-models`: registry, explicit install, SHA-256, provenance,
  license gating, capability queries.
- `eris-inference`: ORT session management, model adapters (trait
  `ModelAdapter` with declared capabilities), segmentation.
- `eris-audio`: decoding (symphonia or rodio-based decoder for
  mp3/wav/ogg), stem mixer, cpal playback.
- `eris-analysis`: DSP baseline (aubio beats, chroma-template chords,
  novelty segmentation, meter heuristics).
- `eris-export`: WAV/MP3/OGG encoders, MIDI (midi-ryu), MusicXML
  writer, mix bounce.
- `eris-ui`: Slint frontend.
- `eris-cli`: headless runner used by CI and verification suites
  (runs jobs without UI — makes headless verification possible).

`eris-cli` exists specifically so every verification suite can run in
CI without a display server.

### D7. Separation pipeline: staged with dependency resolution

The pipeline is a DAG of stages (e.g. base separation → optional second
pass for sub-stems). Stage selection is computed from the user's chosen
categories; internal stages run automatically. Complement ("Other") is
computed as the residual of the mix minus selected stems (per the
complement-logic spec), with:

- reconstruction-fidelity metric (sum of exported stems vs original,
  reported in the run report);
- de-duplication rule for parent+child exports (child stems are
  partitions of the parent stem, never independent re-separations);
- no artificial silence: if the residual is empty, `Other` is not
  exported.

### D8. Segmentation strategy for long tracks

Fixed-length chunks with overlapping context windows, reassembled with
equal-power crossfade at boundaries (model-native chunk sizes per
adapter). Memory pre-check estimates peak usage from model size + chunk
size + available RAM before starting.

### D9. Device abstraction

`InferenceBackend` trait: CPU (always), CUDA/DirectML (optional
packages). Auto mode probes detected devices against the verified
backend matrix (model × backend × quality-verified); unverified
combinations are never offered. CPU-vs-GPU numerical comparison is a
CI/verification harness comparing outputs within a tolerance.

### D10. Error taxonomy and logging

A typed `ErisError` enum mirrors the 10 distinct user-facing classes;
every error carries a class, a user message, and a logged (sanitized)
detail. Logging: `tracing` + rotating file appender writing to
`<workspace>/.eris/logs/`, with a privacy filter that never emits audio
content, credentials, or full private paths (paths are shortened/hashed
in logs).

### D11. Build, CI, and fail-closed gating

- Build: cargo; Linux (native) and Windows (native) GitHub Actions
  runners. Packaging: AppImage + .deb (Linux), NSIS installer +
  portable (Windows). GPU runtime packages built separately.
- Fail-closed gate: a CI step (and a local script) validates every
  model referenced by the build against the registry (registered,
  hash, provenance, license, capabilities) BEFORE packaging; public
  builds fail on any violation. Experimental builds bypass only with
  the explicit "LOCAL DEVELOPMENT BUILD - DO NOT DISTRIBUTE" marker.
- Review report generator: assembles the 11-item report from CI
  artifacts, registry data, and test results.

### D12. Verification-driven workflow

Per capability, tasks are ordered: (1) write verification tests from
spec scenarios, (2) implement, (3) run the suite. Traceability: each
test references its requirement ID. Special suites: reconstruction
fidelity, CPU/GPU consistency, fail-closed build gate, license/
provenance validation, honest availability (disabled options produce no
files).

## Risks / Trade-offs

- [Model quality on CPU is slow] → int8 variants, SCNet's small size,
  segmentation, ETA visibility; GPU as optional verified packages.
- [Weights licenses in this ecosystem are ambiguous] → fail-closed
  gating + registry records ambiguity honestly; categories stay disabled
  until cleared. Do not reduce quality for licenses (manifest rule):
  report blockages instead.
- [SCNet MUSDB-ckpt ambiguity] → recorded in registry as "dataset terms
  unsettled"; acceptable only under the private-use policy; revisit if
  policy changes.
- [DSP baseline analysis quality is modest] → honest estimate labels +
  report limitations; upgrade path to ML models when ONNX exports
  mature.
- [ORT bundling size (~100–300 MB with providers)] → CPU-only base
  build; GPU providers as optional packages.
- [Slint theming vs full palette editor] → design phase confirms the
  palette-editing surface early (D-UI); risk of needing custom Slint
  styling work.
- [yt-dlp is Python-based] → accepted trade-off: external, explicitly
  installed tool, never embedded, only for ingestion; keeps the app
  native.
- [Windows audio (WASAPI exclusive/low-latency) differences] →
  cpal defaults + CI smoke tests on Windows runner; buffer-size
  configuration.

## Migration Plan

Greenfield: no migration. Bootstrap order is defined in tasks.md
(foundation crates first, then capabilities in dependency order:
workspace → models → inference → audio → separation → player/export →
analysis/score → UI polish → CI/release).

## Open Questions

- Exact reconstruction-error tolerance thresholds (per stem type) —
  tune empirically during the fidelity suite; does not change specs.
- Default audio buffer size / latency target per platform — tune during
  player implementation.
- Windows code-signing certificate choice (self-signed for baseline vs
  purchased cert later) — release-cycle decision.
- Final pinned model versions/URLs — resolved during model-install
  implementation against the research registry.