# Spec Delta: build-release

## Purpose

Defines how eris is built, verified, and released: reproducible source
builds for Linux and Windows, CI on GitHub, fail-closed public builds
with model verification, marked experimental builds, and the review
report generated from real data.

## ADDED Requirements

### Requirement: Build from source on both platforms

The project SHALL provide documented, reproducible instructions and
scripts to build the application from source code on Linux and Windows.

#### Scenario: Clean-clone build

- **WHEN** a developer follows the documented steps on a clean Linux or Windows machine
- **THEN** the application builds successfully without undocumented manual steps

### Requirement: CI builds and test execution

Continuous Integration on GitHub SHALL build the application for Linux
and Windows on every push and SHALL run all test suites (unit,
integration, verification) as part of the pipeline.

#### Scenario: Push triggers pipeline

- **WHEN** code is pushed to the repository
- **THEN** CI produces Linux and Windows builds and runs all test suites, reporting pass/fail per suite

### Requirement: Fail-closed public builds

Public (distributable) builds SHALL fail when any model referenced by
the build is not registered, is altered (hash mismatch), lacks
provenance, lacks clear license authorization, or lacks the required
capabilities.

#### Scenario: Public build with a tampered model

- **WHEN** a public build is attempted while a referenced model fails verification
- **THEN** the build fails with a message identifying the model and the failed check

#### Scenario: Public build with all models valid

- **WHEN** a public build is attempted with all referenced models registered, hash-consistent, provenance-complete, and license-authorized
- **THEN** the build proceeds and produces distributable artifacts

### Requirement: Experimental build variant

An experimental build variant SHALL exist for local development and
SHALL be explicitly marked as "LOCAL DEVELOPMENT BUILD - DO NOT
DISTRIBUTE".

#### Scenario: Experimental build produced

- **WHEN** an experimental build is produced
- **THEN** the artifact carries the do-not-distribute marker visibly (e.g. in the application's about/version view and artifact name)

### Requirement: Installer hashes and signing status

Release artifacts (installers) SHALL have SHA-256 hashes computed and
recorded, and the signing status of the build SHALL be tracked and
reported.

#### Scenario: Hashes for installers

- **WHEN** release artifacts are produced
- **THEN** a SHA-256 hash is recorded for each installer and the signing status is documented

### Requirement: Review report from real data

After each important review, the project SHALL deliver a report
containing: implemented functions, models used, verified licenses,
removed dependencies, tests performed, equipment and OS versions
tested, CPU and GPU results, errors found and fixed, pending
limitations, signing status, and installer hashes. The report SHALL be
generated from real data (CI artifacts, model registry, test results)
wherever possible, and SHALL live in the repository.

#### Scenario: Review cycle report

- **WHEN** an important review cycle completes
- **THEN** the report exists in the repository, its sections are populated from actual pipeline/registry/test data, and unsupported claims are absent

### Requirement: Project license

The project SHALL be distributed under the GPL-3.0 license, with the
license file present in the repository.

#### Scenario: License file

- **WHEN** the repository is inspected
- **THEN** the GPL-3.0 license file is present at the repository root