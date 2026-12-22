//! Audio export encoders.
//!
//! WAV is native. MP3/OGG use an explicitly-probed external encoder
//! (ffmpeg) — the same pattern as the yt-dlp ingestion tool: never
//! embedded, never silently installed; when unavailable, the format is
//! reported as unavailable with an explanation (integrity rule).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use fs2::FileExt;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

use crate::wav;

/// An exportable audio format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    /// WAV (native, lossless).
    Wav,
    /// MP3 (external encoder).
    Mp3,
    /// Ogg/Vorbis (external encoder).
    Ogg,
}

impl AudioFormat {
    /// File extension (without dot).
    #[must_use]
    pub fn extension(&self) -> &'static str {
        match self {
            AudioFormat::Wav => "wav",
            AudioFormat::Mp3 => "mp3",
            AudioFormat::Ogg => "ogg",
        }
    }

    /// The external tool required for this format, if any.
    #[must_use]
    pub fn external_tool(&self) -> Option<&'static str> {
        match self {
            AudioFormat::Wav => None,
            AudioFormat::Mp3 | AudioFormat::Ogg => Some("ffmpeg"),
        }
    }
}

/// Whether an encoder for the format is available on this machine
/// (explicit probe; never installs anything silently).
#[must_use]
pub fn encoder_available(format: AudioFormat) -> bool {
    match format.external_tool() {
        None => true, // native
        Some(tool) => Command::new(tool)
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success()),
    }
}

/// Exports audio samples to a file inside the workspace
/// (`<workspace>/exports/<name>.<ext>`).
///
/// Uses non-blocking exclusive locking on the target: when the file is
/// locked by another application, the export fails with the
/// file-locked class and leaves the existing file untouched.
///
/// # Errors
///
/// - [`ErisError::FileLocked`]: target locked by another application.
/// - [`ErisError::IncompatibleFormat`]: encoder unavailable for the
///   format (with explanation), or invalid parameters.
/// - [`ErisError::PermissionDenied`]: access problems.
pub fn export_audio(
    ws: &Workspace,
    name: &str,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    format: AudioFormat,
) -> Result<PathBuf, ErisError> {
    if name.is_empty() || name.contains('/') || name.contains('\\') {
        return Err(ErisError::IncompatibleFormat {
            detail: "export name must be a simple name".to_string(),
        });
    }
    if !encoder_available(format) {
        let tool = format.external_tool().unwrap_or("unknown");
        return Err(ErisError::IncompatibleFormat {
            detail: format!(
                "{format:?} encoder unavailable: the external tool '{tool}' is not installed. \
                 Install it explicitly to enable this format (nothing is installed silently)."
            ),
        });
    }

    // WAV: native encoding.
    let bytes = match format {
        AudioFormat::Wav => wav::wav_bytes_16bit(samples, sample_rate, channels)?,
        _ => encode_external(ws, samples, sample_rate, channels, format)?,
    };

    let rel = Path::new("exports").join(format!("{name}.{}", format.extension()));
    let target = ws.resolve_inside(&rel)?;
    write_locked(&target, &bytes)?;
    Ok(target)
}

/// Encodes via the external tool (ffmpeg): WAV temp inside the
/// workspace tmp dir -> encoded bytes; temp cleaned up afterwards.
fn encode_external(
    ws: &Workspace,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    format: AudioFormat,
) -> Result<Vec<u8>, ErisError> {
    let tmp_wav = ws
        .resolve_inside(Path::new(&format!(
            ".eris/tmp/export-{}-{}.wav",
            std::process::id(),
            format.extension()
        )))
        .map_err(|_| ErisError::PermissionDenied {
            path: ".eris/tmp".to_string(),
        })?;
    let tmp_out = ws
        .resolve_inside(Path::new(&format!(
            ".eris/tmp/export-{}-{}.{}",
            std::process::id(),
            format.extension(),
            format.extension()
        )))
        .map_err(|_| ErisError::PermissionDenied {
            path: ".eris/tmp".to_string(),
        })?;

    wav::wav_bytes_16bit(samples, sample_rate, channels)
        .and_then(|bytes| write_all_best_effort(&tmp_wav, &bytes))?;

    let codec = match format {
        AudioFormat::Mp3 => "libmp3lame",
        AudioFormat::Ogg => "libvorbis",
        _ => unreachable!("external formats only"),
    };
    let status = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(&tmp_wav)
        .args(["-c:a", codec])
        .arg(&tmp_out)
        .status()
        .map_err(|e| ErisError::IncompatibleFormat {
            detail: format!("external encoder failed to run: {e}"),
        })?;
    if !status.success() {
        return Err(ErisError::IncompatibleFormat {
            detail: format!("external encoder exited with {status}"),
        });
    }

    let bytes = fs::read(&tmp_out).map_err(|_| ErisError::PermissionDenied {
        path: tmp_out.display().to_string(),
    })?;
    let _ = fs::remove_file(&tmp_wav);
    let _ = fs::remove_file(&tmp_out);
    Ok(bytes)
}

/// Writes bytes, best effort (temp files).
fn write_all_best_effort(path: &Path, bytes: &[u8]) -> Result<(), ErisError> {
    fs::write(path, bytes).map_err(|_| ErisError::PermissionDenied {
        path: path.display().to_string(),
    })
}

/// Writes the target file with non-blocking exclusive locking.
///
/// A locked target yields [`ErisError::FileLocked`] and leaves the
/// existing file untouched (the lock is acquired before truncation).
pub(crate) fn write_locked(target: &Path, bytes: &[u8]) -> Result<(), ErisError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|_| ErisError::PermissionDenied {
            path: parent.display().to_string(),
        })?;
    }
    // Truncation is deliberately deferred until after the lock is
    // acquired (set_len below), so a locked existing file is never
    // touched by the open itself.
    #[allow(clippy::suspicious_open_options)]
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .open(target)
        .map_err(|_| ErisError::PermissionDenied {
            path: target.display().to_string(),
        })?;

    file.try_lock_exclusive().map_err(|e| {
        // Unix reports lock contention as WouldBlock (EAGAIN);
        // Windows reports it as ERROR_LOCK_VIOLATION (33). Both are
        // the "file locked by another application" class.
        let locked = e.kind() == std::io::ErrorKind::WouldBlock
            || e.raw_os_error() == Some(33);
        if locked {
            ErisError::FileLocked {
                path: target.display().to_string(),
            }
        } else {
            ErisError::PermissionDenied {
                path: target.display().to_string(),
            }
        }
    })?;

    file.set_len(0).map_err(|_| ErisError::PermissionDenied {
        path: target.display().to_string(),
    })?;
    file.write_all(bytes)
        .map_err(|_| ErisError::PermissionDenied {
            path: target.display().to_string(),
        })?;
    file.unlock().ok();
    Ok(())
}
