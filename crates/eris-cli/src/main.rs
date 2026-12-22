//! Headless command-line entry point for eris.
//!
//! Used by CI and the verification suites to run jobs without a UI.

/// Prints the application identity.
fn main() {
    println!(
        "{} v{} (headless CLI)",
        eris_core::app_name(),
        env!("CARGO_PKG_VERSION")
    );
}
