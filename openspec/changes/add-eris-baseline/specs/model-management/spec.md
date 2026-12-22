# Spec Delta: model-management

## Purpose

Governs the AI models eris may use: explicit user-driven installation,
hash verification, a provenance/license registry (code vs weights
separately), fail-closed validation, and honest capability-based
availability reporting.

## ADDED Requirements

### Requirement: Explicit model installation

The application SHALL install AI models only as an explicit, user-driven
step. It SHALL NOT download models silently while processing a track.

#### Scenario: User installs a model

- **WHEN** the user chooses a model from the model manager and confirms installation
- **THEN** the model is downloaded to the workspace, verified, and registered

#### Scenario: Separation needs a missing model

- **WHEN** a separation run requires a model that is not installed
- **THEN** the run reports the "model absent" error class with the model name and installation guidance, and does not download anything silently

### Requirement: SHA-256 verification

Every installed model SHALL have its SHA-256 hash recorded and verified
at installation and before use. A hash mismatch SHALL abort the
operation with the "incorrect hash" error class.

#### Scenario: Altered model detected

- **WHEN** an installed model file no longer matches its recorded SHA-256 hash
- **THEN** the application refuses to use it, reports the incorrect-hash error class, and records the event

### Requirement: Provenance registry

The application SHALL maintain a registry entry per model recording:
origin (source URL), version, code license, weights license, author, and
declared capabilities. The registry SHALL be stored inside the workspace.

#### Scenario: Model registered after install

- **WHEN** a model installation completes
- **THEN** its registry entry exists in the workspace with origin, version, code license, weights license, author, and capabilities

### Requirement: Code license distinct from weights license

The registry SHALL store the code license and the weights license as
separate fields. The application SHALL NOT infer weights usability from
the repository license alone.

#### Scenario: MIT repository with research-only weights

- **WHEN** a model's repository is MIT-licensed but its weights carry separate or research-only terms
- **THEN** the registry records both licenses independently and the weights terms drive whether the model may be used

### Requirement: License suitability gating

The application SHALL evaluate each model's weights license against the
project policy (private, non-commercial use of an open-source tool).
Models whose terms do not permit the intended use SHALL be marked
unusable with an explanation. Models with non-commercial terms SHALL
only be offered for explicit private use, with their license terms
surfaced to the user at install time.

#### Scenario: NC-licensed model offered

- **WHEN** the user browses models and a non-commercial-licensed model is listed
- **THEN** the install confirmation displays the license terms and requires explicit acceptance

#### Scenario: Incompatible license

- **WHEN** a model's weights terms are unknown or incompatible with the policy
- **THEN** the model is marked unusable, the reason is shown, and no separation category depends on it

### Requirement: Fail-closed runtime validation

Before any use, the application SHALL validate that a model is
registered, hash-consistent, provenance-complete, license-authorized,
and declares the required capabilities. Validation failure SHALL block
the operation (fail-closed).

#### Scenario: Unregistered model referenced

- **WHEN** a pipeline stage references a model absent from the registry
- **THEN** the operation fails with the model-absent/unregistered condition and nothing is produced

### Requirement: Capability-driven availability

The list of stem categories offered to the user SHALL be derived from
the capabilities declared by installed, validated models. Categories
without a validated model SHALL be shown disabled with an explanation of
why they are unavailable.

#### Scenario: Category without a model

- **WHEN** the user opens the track selection view and a category has no installed validated model
- **THEN** the option appears disabled with an explanation, and selecting the rest of the categories never produces a file for it

#### Scenario: Model installed later

- **WHEN** the user installs a model that adds a new capability
- **THEN** the corresponding category becomes enabled without redesign, using the existing model interface

### Requirement: Model removal and update

The application SHALL support explicit removal and update of installed
models, re-running hash verification and registry updates. Updates SHALL
NOT occur silently during processing.

#### Scenario: User removes a model

- **WHEN** the user removes an installed model
- **THEN** its files and registry entry are removed from the workspace and dependent categories become disabled with explanations