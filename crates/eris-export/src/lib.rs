//! Export capabilities for eris: audio (WAV native, MP3/OGG via
//! explicitly-probed external encoder), MIDI (SMF), MusicXML scores,
//! and configured-mix bounce.

pub mod bounce;
pub mod encoder;
pub mod midi;
pub mod musicxml;
pub mod wav;

/// Returns the application name, resolved through the single
/// project-name constant defined in `eris-core`.
///
/// @return The application name.
pub fn app_name() -> &'static str {
    eris_core::PROJECT_NAME
}

#[cfg(test)]
mod tests {
    /// The application name must resolve through the single
    /// project-name constant (no duplicated literals).
    #[test]
    fn app_name_resolves_through_core_constant() {
        assert_eq!(crate::app_name(), eris_core::PROJECT_NAME);
    }
}
