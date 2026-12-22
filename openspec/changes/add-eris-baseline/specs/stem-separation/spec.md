# Spec Delta: stem-separation

## Purpose

Defines the local multi-stage stem separation pipeline: category
selection, the mandatory complement ("Other") logic, reconstruction
fidelity, honest output, and progress/cancellation behavior.

## ADDED Requirements

### Requirement: Category selection from available models

The user SHALL select which stem categories to export from a list whose
enabled options reflect installed, validated models. Unavailable
categories SHALL be shown disabled with an explanation.

#### Scenario: Select available categories

- **WHEN** the user selects one or more enabled categories and presses START
- **THEN** the pipeline separates exactly the selected categories (plus the complement when applicable)

#### Scenario: Unavailable category shown

- **WHEN** a category has no validated model
- **THEN** the option is displayed disabled with an explanation of why, and no separation or file is produced for it

### Requirement: No fake or silent output

The application SHALL NOT present fake options and SHALL NOT generate
silent or empty files to pretend a separation exists.

#### Scenario: Requested category cannot be separated

- **WHEN** a selected category cannot be separated by any validated model
- **THEN** the run reports the limitation in its report and produces no file for that category

### Requirement: Hidden internal pipeline stages

The application SHALL execute the internal pipeline stages required by
the selected categories, even when the user did not select intermediate
results. The user SHALL NOT need to understand dependencies between
models.

#### Scenario: Sub-stem requested requires a prior stage

- **WHEN** the user selects a category that depends on an earlier separation stage
- **THEN** the application runs the required stages internally and presents only the selected results

### Requirement: Complement stem generation

When the user does not select all categories, the application SHALL
export an `Other` stem containing everything that was not selected. When
all categories are selected, `Other` SHALL be generated only if real
residual material remains. `Other` SHALL never be an artificially
created silent file.

#### Scenario: Only vocals selected

- **WHEN** the user selects only "Vocals"
- **THEN** the export set contains `Vocals` and `Other`, where `Other` contains everything that is not voice

#### Scenario: Only drums selected

- **WHEN** the user selects only "Drums"
- **THEN** the export set contains the full drums stem (and its detail sub-tracks when applicable) plus `Other`, where `Other` contains everything that is not drums

#### Scenario: All categories selected with no residual

- **WHEN** the user selects all available categories and no real residual material remains
- **THEN** no `Other` file is generated

### Requirement: Real sub-stem separation

Detailed sub-stems (e.g. lead vocal vs backing vocals, vocal effects,
noise) SHALL be produced by real separation stages. Vocal effects SHALL
not be a copy of the voice stem, and noise SHALL be a genuinely
independent track. Sub-stems SHALL only be offered where a validated
model exists for them.

#### Scenario: Vocal effects requested without a model

- **WHEN** the user requests vocal effects and no validated model exists
- **THEN** the option is disabled/explained and no derived copy of the vocal stem is produced

### Requirement: Reconstruction fidelity

The sum of the exported main stems plus `Other` SHALL reconstruct the
original mix with the smallest practicable error. The reconstruction
error metric SHALL be computed for each run and recorded in the run
report.

#### Scenario: Fidelity measured after a run

- **WHEN** a separation run completes
- **THEN** the report contains the reconstruction error metric comparing the sum of all stems against the original mix

### Requirement: No duplicated material in parent+child exports

When a general stem and its sub-stems are exported simultaneously, the
application SHALL NOT duplicate material (the same audio SHALL NOT be
counted in both the parent and the child stems beyond their defined
relationship).

#### Scenario: Full drums plus drum sub-stems

- **WHEN** the user exports full drums together with kick/snare/toms/cymbals
- **THEN** the exported files together account for the drum material once, without double-counting

### Requirement: Progress reporting

During separation the application SHALL show progress as a percentage
bar and an ETA.

#### Scenario: Separation in progress

- **WHEN** a separation run is active
- **THEN** the UI displays a percentage bar and an estimated time of arrival that update as processing advances

### Requirement: Safe cancellation

The user SHALL be able to cancel a separation at any moment safely,
leaving no corrupted partial state. Cancellation SHALL be reported with
the "user cancellation" error class.

#### Scenario: Cancel mid-run

- **WHEN** the user cancels a separation in progress
- **THEN** the run stops cleanly, resources are released, no partial file is presented as a valid result, and the application remains fully usable

### Requirement: Run report

Each separation run SHALL produce a report stored inside the workspace,
recording the outcome, disabled/limited categories, limitations, and the
reconstruction fidelity metric.

#### Scenario: Report after a completed run

- **WHEN** a run finishes (completed or cancelled)
- **THEN** a report file exists in the workspace describing the results and any limitations encountered