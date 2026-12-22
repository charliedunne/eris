//! Model governance for eris: registry, explicit installation,
//! SHA-256 verification, provenance/license metadata, fail-closed
//! validation, and capability-based availability.

pub mod category;
pub mod install;
pub mod license;
pub mod registry;

pub use install::is_usable;
pub use license::license_status;

use sha2::{Digest, Sha256};

/// Computes the SHA-256 hash of the given data as a lowercase hex string.
///
/// @param data The bytes to hash.
/// @return The 64-character lowercase hex digest.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
