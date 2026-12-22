# eris

Desktop application for separating music mixes into independent stems
using local AI models — private, offline, and built to run on modest PCs.

> **Project name note:** the project name is defined as a single constant
> (`eris_core::PROJECT_NAME`) referenced by every crate, so renaming the
> project is a one-place change.

## Status

Baseline implementation in progress — 61/64 tasks of
[`openspec/changes/add-eris-baseline/`](openspec/changes/add-eris-baseline/)
complete and verified (proposal, capability specs, design decisions,
and task list live there).

What works today (all local, all verified):

- **Workspace containment**: everything eris writes (stems, reports,
  logs, settings, models, caches) stays inside the user-selected
  workspace (`.eris/` subdirs); audited by a containment test.
- **Stem separation pipeline**: staged DAG with dependency resolution,
  complement ("Other") logic, reconstruction-fidelity metric,
  cancellation, job-state persistence, and honest run reports. Real
  ONNX model stages plug into the same interface; the baseline ships
  deterministic verification stages (labeled as such) plus the
  fail-closed model registry/license gating.
- **Music analysis** (pure-Rust DSP): beats/tempo, meter, key,
  chords, structure, modulations — every attribute honestly labeled
  as an estimate with recorded limitations.
- **Exports**: WAV (native), MP3/OGG (explicitly-probed external
  encoder), MIDI (gated on verified transcription models), MusicXML
  scores, configured-mix bounce.
- **Player/mixer engine**: synchronized multi-stem playback with live
  per-stem volume/mute (cpal).
- **UI** (Slint): the full workflow — workspace selection, ingestion,
  track selection (disabled categories explained), progress/cancel,
  player/mixer with per-track menus, editable color palette
  (persisted in the workspace), and distinct error surfaces for all
  ten error classes. Design system: [`docs/design-system.md`](docs/design-system.md).
- **Observability**: rotating privacy-scrubbed logs inside the
  workspace, startup recovery of stale jobs, per-run reports.

## Building from source

### Prerequisites

- [Rust](https://rustup.rs) (stable toolchain, with `clippy` and `rustfmt`)

### Build

```sh
cargo build --workspace
```

### Run the desktop app

```sh
cargo run -p eris-ui --bin eris-gui
```

### Run the headless CLI

```sh
cargo run -p eris-cli -- audio-check
cargo run -p eris-cli -- verify-separation --workspace <dir> --input <audio>
cargo run -p eris-cli -- analyze --workspace <dir> --input <audio>
```

`verify-separation` runs the deterministic verification pipeline
(honestly labeled in the report); `analyze` runs the baseline DSP
musical analysis and writes a report inside the workspace.

### Run tests

```sh
cargo test --workspace
```

On machines without an x86_64 CPU with AVX2 support (Intel 2011+ /
AMD 2017+), the prebuilt ONNX Runtime binaries used by the `onnx`
feature crash at startup. Run the pure-logic test suite there with:

```sh
cargo test --workspace --no-default-features
```

(The `onnx` feature is verified in CI, which runs on AVX2-capable
hardware. Exotic hosts can link a custom ONNX Runtime build via
`ORT_LIB_PATH`.)

### Lint and format checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
```

Packaging (AppImage/.deb for Linux via `scripts/package_linux.sh`,
NSIS installer + portable build for Windows via
`scripts/package_windows.nsi`) is wired into CI; release artifacts are
SHA-256 hashed and signing-status tracked (`scripts/hash_artifacts.py`).

## Continuous integration

GitHub Actions builds and tests both Linux and Windows on every push
(see [`.github/workflows/ci.yml`](.github/workflows/ci.yml)). Public
builds are fail-closed with respect to AI model governance.

## License

GPL-3.0-only. See [LICENSE](LICENSE).