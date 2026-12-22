# Tasks

Workflow rule (verification-driven): within each group, tests are
written first (derived from the spec scenarios), then implementation,
then the suite is run. Every task states its verification.

## 1. Project scaffolding

- [x] 1.1 Create the cargo workspace with crate skeletons (`eris-core`, `eris-models`, `eris-inference`, `eris-audio`, `eris-analysis`, `eris-export`, `eris-ui`, `eris-cli`); verify `cargo check --workspace` passes
- [x] 1.2 Define the project name as a single constant (`PROJECT_NAME`) in `eris-core`, referenced by all crates; verify a unit test resolves the app name from every crate through the constant
- [x] 1.3 Add the GPL-3.0 LICENSE file and a README with build-instructions stub; verify LICENSE exists at repo root and README build section is present
- [x] 1.4 Configure rustfmt + clippy and run them in CI config; verify `cargo clippy --workspace` passes on the skeleton

## 2. Core: workspace, errors, config

- [ ] 2.1 Write workspace verification tests from `specs/workspace/spec.md` scenarios (selection, containment, state persistence, unwritable folder); verify tests exist and fail before implementation
- [ ] 2.2 Implement the workspace model (selection, initialization, `.eris/` state layout); verify workspace tests pass
- [ ] 2.3 Implement strict containment enforcement (all writes guarded to the workspace); verify a filesystem-watching test proves no file is created outside the workspace during a simulated run
- [ ] 2.4 Implement the typed error taxonomy (`ErisError`) with the 10 distinct classes; verify unit tests map every class to a distinct user message
- [ ] 2.5 Implement settings and color-palette persistence inside the workspace; verify round-trip save/load test passes

## 3. Model management

- [ ] 3.1 Write verification tests from `specs/model-management/spec.md` scenarios (registry fields, hash verification, license gating, fail-closed validation, capability availability, removal); verify tests fail before implementation
- [ ] 3.2 Implement the model registry with provenance metadata (origin, version, code license, weights license, author, capabilities) stored in the workspace; verify registry tests pass
- [ ] 3.3 Implement explicit install flow with SHA-256 verification and mismatch rejection; verify install tests pass, including the tampered-file (incorrect hash) case
- [ ] 3.4 Implement license-suitability gating (permissive OK, NC with explicit acceptance, unknown/incompatible blocked with explanation); verify gating tests pass
- [ ] 3.5 Implement capability-driven category availability (enabled/disabled + explanations); verify availability tests pass, including "model installed later enables category"
- [ ] 3.6 Implement model removal and update with re-verification; verify removal/update tests pass

## 4. Inference layer

- [ ] 4.1 Write backend tests from `specs/compute-backends/spec.md` scenarios (detection, verified matrix, fallback, no silent GPU failure, device-independent output); verify tests fail before implementation
- [ ] 4.2 Implement the `InferenceBackend` trait and CPU backend on ONNX Runtime (`ort`); verify a CPU session runs inference on a small test model
- [ ] 4.3 Implement the model adapter interface (declared capabilities) and adapters for the baseline models (SCNet int8, KimberleyJSN MBR vocals, Basic Pitch, Kong piano); verify adapter conformance tests pass and each model's license/caveats are recorded in the registry
- [ ] 4.4 Implement segmentation with context windows and crossfade reassembly; verify continuity test shows no boundary artifacts versus the reference implementation on a long test track
- [ ] 4.5 Implement memory pre-check estimation; verify the insufficient-memory path produces the distinct error class and offers segmentation
- [ ] 4.6 Implement optional GPU providers (CUDA/DirectML) behind feature flags and the verified-backend matrix; verify the CPU-only build runs without GPU features and GPU feature compilation succeeds in CI

## 5. Audio engine

- [ ] 5.1 Write tests for decoding (mp3/wav/ogg), mixer gain/mute, and stem synchronization; verify tests fail before implementation
- [ ] 5.2 Implement audio decoding to a workspace working copy plus in-memory stems; verify per-format decode tests pass and an unsupported format yields the incompatible-format error class
- [ ] 5.3 Implement the stem mixer (per-track linear gain + mute in the audio callback); verify mixer unit tests (gain linearity, muted stem silence, synchronized mixing)
- [ ] 5.4 Implement cpal playback with transport controls (play/pause/stop/seek); verify playback integration test runs headless via `eris-cli` on a null audio device
- [ ] 5.5 Implement the audio-device-unavailable error path; verify the error-class test passes

## 6. Stem separation pipeline

- [ ] 6.1 Write fidelity and complement tests from `specs/stem-separation/spec.md` scenarios (selection matrix: vocals-only, drums-only, several, all; residual-only-when-real; no artificial silence; parent+child de-duplication; fidelity metric); verify tests fail before implementation
- [ ] 6.2 Implement the staged pipeline DAG with dependency resolution (internal stages run automatically); verify resolution tests pass for sub-stem-requiring selections
- [ ] 6.3 Implement complement computation and `Other` export rules; verify complement tests pass for every selection scenario
- [ ] 6.4 Implement the reconstruction-fidelity metric and wire it into the run report; verify the metric stays within the agreed tolerance on the reference test track
- [ ] 6.5 Implement progress reporting (percentage + ETA), safe cancellation, and job-state persistence; verify cancellation test: clean stop, no partial file presented as valid, retry works
- [ ] 6.6 Implement run-report generation (outcome, disabled/limited categories, limitations, fidelity metric); verify report content test passes
- [ ] 6.7 End-to-end separation verification via `eris-cli` on a reference track producing stems + `Other` + report; verify all stem-separation spec scenarios pass headless

## 7. Exports

- [ ] 7.1 Write tests for audio export formats, MIDI export, mix bounce, and file-locked handling; verify tests fail before implementation
- [ ] 7.2 Implement WAV/MP3/OGG stem export; verify round-trip tests (re-decode exported file and compare against source stem within tolerance)
- [ ] 7.3 Implement MIDI export via the transcription adapters, gated on a validated model being installed; verify MIDI content test passes and the unavailable-model path produces no file
- [ ] 7.4 Implement configured-mix bounce honoring current volume/mute; verify the bounce test confirms muted stems are inaudible and gains are applied
- [ ] 7.5 Implement MusicXML score export (melody and/or harmony) with low-confidence limitation notes; verify MusicXML parses as valid and the limitation-note test passes

## 8. Music analysis (DSP baseline)

- [ ] 8.1 Write tests from `specs/music-analysis/spec.md` scenarios (structure, chords, key, modulation estimate, meter estimate, honest quality labels); verify tests fail before implementation
- [ ] 8.2 Implement beat/downbeat tracking on aubio; verify beat tests pass within tolerance on the reference track
- [ ] 8.3 Implement chord and key detection via chroma template matching; verify chord tests pass on a known-progression reference track
- [ ] 8.4 Implement structure segmentation via novelty functions; verify section detection (verse/chorus/bridge) passes on the reference track
- [ ] 8.5 Implement meter and modulation heuristics with estimate labels; verify estimate-label tests pass and limitations appear in the run report

## 9. User interface

- [ ] 9.1 Write the design-system document (color tokens, typography, spacing, iconography) implementing the minimalist/elegant/personality direction; verify a sample screen conforms against a documented review checklist
- [ ] 9.2 Implement workspace-selection and ingestion screens; verify the flow is drivable headless via Slint test harness or `eris-cli`
- [ ] 9.3 Implement the track-selection screen with disabled + explained categories; verify disabled options are unselectable and produce no files
- [ ] 9.4 Implement the START/progress screen (percentage bar, ETA, cancel control); verify progress UI test updates and cancel works mid-run
- [ ] 9.5 Implement the player/mixer view with per-track dropdown (export audio, export MIDI, analysis) and the mix-export option; verify menu options render with unavailable entries disabled + explained
- [ ] 9.6 Implement the editable color palette with persistence and reset; verify palette round-trip and immediate-apply tests pass
- [ ] 9.7 Implement settings screen and distinct error-message surfaces for all 10 error classes; verify each class renders its distinct message

## 10. Observability

- [ ] 10.1 Write tests for log rotation, privacy scrubbing, crash recovery, and job-state inspection; verify tests fail before implementation
- [ ] 10.2 Implement the rotating log appender at `<workspace>/.eris/logs`; verify rotation test passes
- [ ] 10.3 Implement the log privacy filter (no audio content, credentials, or full private paths); verify scrubbing tests pass
- [ ] 10.4 Implement startup recovery (stale-state cleanup) and clean job retry; verify the crash-recovery integration test passes

## 11. Build and release

- [ ] 11.1 Implement the fail-closed model verification script and CI gate step; verify the build FAILS with a tampered, unregistered, provenance-less, or unlicensed model and PASSES with valid models
- [ ] 11.2 Set up the GitHub Actions matrix (Linux + Windows): build, lint, all test suites; verify CI is green on push for both platforms
- [ ] 11.3 Implement packaging: AppImage + .deb (Linux), NSIS installer + portable build (Windows); verify CI produces all artifacts
- [ ] 11.4 Implement the experimental build variant with the "LOCAL DEVELOPMENT BUILD - DO NOT DISTRIBUTE" marker; verify the marker appears in the about/version view and artifact name
- [ ] 11.5 Implement installer SHA-256 hashing and signing-status tracking; verify a hash file is produced for every release artifact
- [ ] 11.6 Implement the review-report generator (11 items) from CI artifacts, registry, and test results; verify a generated report has every section populated from real data

## 12. Integration verification

- [ ] 12.1 Full workflow E2E via `eris-cli` (workspace → ingest → separate → export → analyze → report) on Linux and Windows CI; verify every spec scenario in the change passes headless
- [ ] 12.2 CPU-vs-GPU numerical consistency harness; verify outputs are within tolerance where a verified GPU backend exists, otherwise the GPU option is not offered
- [ ] 12.3 Honest-availability sweep: iterate every disabled category and assert zero files are produced; verify the sweep test passes
- [ ] 12.4 Containment audit: run the full workflow with filesystem watching and assert no writes outside the workspace; verify the audit test passes

## Workflow follow-up

- After the project's review requirements are satisfied, archive the change with the archive workflow (`openspec-archive-change`).
- Verify the archived result consolidated into `openspec/specs/`.