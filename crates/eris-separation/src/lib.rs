//! Stem separation pipeline for eris: staged separation with
//! dependency resolution, complement ("Other") logic, reconstruction
//! fidelity, progress/cancellation, job state, and run reports.

pub mod complement;
pub mod fidelity;
pub mod job;
pub mod pipeline;
pub mod recovery;
pub mod report;
pub mod stage;
