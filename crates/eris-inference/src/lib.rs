//! Inference layer for eris: ONNX Runtime backends, model adapters,
//! segmentation, memory management, and the verified backend matrix.
//!
//! CPU is the always-working baseline; GPU acceleration is optional and
//! gated on verification (see [`matrix`] and [`selector`]).

pub mod adapter;
pub mod backend;
pub mod matrix;
pub mod memory;
pub mod segment;
pub mod selector;
