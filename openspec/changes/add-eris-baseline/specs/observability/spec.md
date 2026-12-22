# Spec Delta: observability

## Purpose

Defines logging, the distinct error taxonomy, failure recovery
guarantees, and per-run reports: what the application records, how it
communicates failures, and how it recovers without a system restart.

## ADDED Requirements

### Requirement: Rotating logs inside the workspace

The application SHALL keep rotating logs in a per-user subfolder inside
the selected working directory, with size/count-based rotation so logs
never grow unbounded.

#### Scenario: Log rotation

- **WHEN** the log reaches its rotation threshold
- **THEN** a new log file is started and old logs are rotated/discarded according to the policy, all inside the workspace

### Requirement: Log privacy

The application SHALL NOT log songs (audio content), credentials, full
private paths, or other sensitive content, unless strictly necessary for
diagnosis.

#### Scenario: Sensitive data scrubbing

- **WHEN** an operation involving a user file path or credentials is logged
- **THEN** the log entry contains no full private path, no credentials, and no audio content

### Requirement: Distinct error messages

The application SHALL differentiate failure conditions with distinct,
comprehensible messages for at least these classes: model absent;
incorrect hash; incompatible format; insufficient memory; GPU not
compatible; permission denied; file locked by another application;
network path disconnected; audio device not available; user
cancellation.

#### Scenario: Each class reported distinctly

- **WHEN** any of the defined failure classes occurs
- **THEN** the user sees a message specific to that class (not a generic error), and the class is recorded in the log and run report

### Requirement: Recovery without system restart

The application SHALL recover from failures without requiring a system
restart: no zombie processes or threads, no leaked locked resources, and
jobs can be cancelled and retried cleanly.

#### Scenario: Crash mid-processing

- **WHEN** a processing job fails or the application is killed mid-run
- **THEN** restarting the application releases any stale state, the workspace remains consistent, and the job can be retried

### Requirement: Job state persistence

Long-running job state (progress, stage, configuration) SHALL be
persisted inside the workspace so recovery and reporting can resume or
explain an interrupted run.

#### Scenario: Interrupted run inspected

- **WHEN** a run was interrupted by failure or cancellation
- **THEN** the persisted state allows the application to report what was in progress and offer a clean retry