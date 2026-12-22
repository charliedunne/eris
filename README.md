# eris

Desktop application for separating music mixes into independent stems
using local AI models — private, offline, and built to run on modest PCs.

> **Project name note:** the project name is defined as a single constant
> (`eris_core::PROJECT_NAME`) referenced by every crate, so renaming the
> project is a one-place change.

## Status

Planning phase complete — see [`openspec/changes/add-eris-baseline/`](openspec/changes/add-eris-baseline/)
for the proposal, capability specs, design decisions, and task list.

## Building from source

### Prerequisites

- [Rust](https://rustup.rs) (stable toolchain, with `clippy` and `rustfmt`)

### Build

```sh
cargo build --workspace
```

### Run the headless CLI

```sh
cargo run -p eris-cli
```

### Run tests

```sh
cargo test --workspace
```

### Lint and format checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
```

Packaging instructions (AppImage/.deb for Linux, NSIS/portable for
Windows) will be completed by the build-release tasks.

## Continuous integration

GitHub Actions builds and tests both Linux and Windows on every push
(see [`.github/workflows/ci.yml`](.github/workflows/ci.yml)). Public
builds are fail-closed with respect to AI model governance.

## License

GPL-3.0-only. See [LICENSE](LICENSE).