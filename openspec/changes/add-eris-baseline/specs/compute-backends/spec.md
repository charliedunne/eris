# Spec Delta: compute-backends

## Purpose

Defines the execution backend strategy: CPU always works, optional
verified GPU acceleration, safe detection, fallback, memory handling,
and device-independent output.

## ADDED Requirements

### Requirement: CPU baseline

The application SHALL be fully functional on CPU only. No feature SHALL
require a GPU.

#### Scenario: Run on a machine without GPU

- **WHEN** the application runs on a machine with no compatible GPU
- **THEN** all capabilities (separation, analysis, export) work on CPU, at slower speed if needed

### Requirement: Safe device detection

The application SHALL safely detect CPU, available memory, and
compatible NVIDIA GPUs before offering acceleration options. GPU
options SHALL be presented only when the model and its quality are
verified for that backend.

#### Scenario: GPU present but unverified

- **WHEN** a compatible GPU is detected but the model quality on that backend is not verified
- **THEN** the GPU option is not offered (or is offered disabled with an explanation), and no GPU run is started silently

#### Scenario: No silent GPU failure

- **WHEN** a GPU backend would fail at runtime
- **THEN** the failure is surfaced with a distinct error message; the application never presents a GPU option that fails silently

### Requirement: Device selector

The application SHALL provide a device selector with Automatic, CPU, and
GPU options (GPU offered only when applicable).

#### Scenario: Automatic selection

- **WHEN** the user chooses Automatic and a verified GPU backend is available
- **THEN** the application uses the GPU backend and reports which backend is active

#### Scenario: Manual CPU selection

- **WHEN** the user explicitly selects CPU
- **THEN** processing runs on CPU regardless of available GPUs

### Requirement: Automatic fallback with explanation

When the selected or automatic backend fails or is unavailable, the
application SHALL fall back to CPU automatically and SHALL explain the
fallback clearly to the user.

#### Scenario: GPU run fails at startup

- **WHEN** a GPU-backed run cannot start
- **THEN** the application explains why, retries on CPU, and the run completes on CPU

### Requirement: Memory pre-check

Before processing long tracks, the application SHALL perform a memory
pre-check and SHALL warn the user with a comprehensible message when
memory is insufficient, proposing segmentation instead of failing.

#### Scenario: Long track exceeds available memory

- **WHEN** the user starts processing a long track whose estimated memory need exceeds available memory
- **THEN** the application reports the insufficient-memory error class in plain language and offers segmented processing

### Requirement: Segmentation without continuity loss

Long tracks SHALL be processed in segments that are reassembled without
losing musical continuity (no audible gaps, clicks, or misalignment at
segment boundaries).

#### Scenario: Segmented reassembly

- **WHEN** a long track is processed in segments
- **THEN** the reassembled output has continuous timing and no boundary artifacts relative to a hypothetical whole-track run

### Requirement: Device-independent output

Output SHALL have the same sample rate, duration, and alignment
regardless of the compute device used.

#### Scenario: Same track on CPU and GPU

- **WHEN** the same track is processed on CPU and on a verified GPU backend
- **THEN** both outputs have identical sample rate, duration, and sample alignment

### Requirement: CPU/GPU numerical comparison

The application SHALL provide a means to numerically compare CPU and GPU
outputs to detect significant degradations, and such comparison SHALL be
part of the verification suites.

#### Scenario: Degradation detected

- **WHEN** the CPU-vs-GPU comparison shows a deviation beyond the defined tolerance
- **THEN** the GPU backend is flagged as degraded and is not offered until re-verified

### Requirement: GPU runtimes as optional packages

GPU runtime dependencies SHALL NOT be bundled in the base installation
when they can be supplied as optional packages. The base (CPU) edition
SHALL remain fully functional without them.

#### Scenario: Base install without GPU runtimes

- **WHEN** the user installs the base application
- **THEN** no multi-gigabyte GPU runtime is required, and GPU acceleration can be added later via an optional package