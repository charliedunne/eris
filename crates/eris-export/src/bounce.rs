//! Configured-mix bounce: renders the stems with the current per-track
//! volume/mute settings to a new audio file (spec: export-stems).

use std::path::PathBuf;

use eris_audio::mixer::StemMixer;
use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::encoder::{self, AudioFormat};

/// Bounces the configured mix (current gains/mutes) to a WAV file
/// inside the workspace.
///
/// # Errors
///
/// Propagates the encoder/workspace errors of
/// [`encoder::export_audio`].
pub fn bounce_mix(
    ws: &Workspace,
    name: &str,
    mixer: &StemMixer,
    frames: usize,
) -> Result<PathBuf, ErisError> {
    let mixed = mixer.render_range(0, frames);
    encoder::export_audio(
        ws,
        name,
        &mixed,
        mixer.sample_rate(),
        mixer.channels(),
        AudioFormat::Wav,
    )
}
