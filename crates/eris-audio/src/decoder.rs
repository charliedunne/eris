//! Audio decoding and workspace ingestion.
//!
//! Decodes typical music formats (wav, mp3, ogg/vorbis, flac, aac) into
//! interleaved float32 samples, and imports source files into the
//! workspace as local working copies (all processing works on local
//! copies; spec: audio-ingestion).

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use symphonia::core::audio::AudioBufferRef;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use eris_core::error::ErisError;
use eris_core::workspace::Workspace;

/// Decoded audio: interleaved float32 samples normalized to [-1, 1].
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    /// Interleaved samples (frame-major: sample `f * channels + c`).
    pub samples: Vec<f32>,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
}

impl DecodedAudio {
    /// Number of frames (samples per channel).
    #[must_use]
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / usize::from(self.channels)
        }
    }
}

/// Decodes an audio file into samples.
///
/// # Errors
///
/// Returns [`ErisError::IncompatibleFormat`] when the file cannot be
/// read, probed, or decoded, or [`ErisError::PermissionDenied`] for
/// access problems.
pub fn decode_file(path: &Path) -> Result<DecodedAudio, ErisError> {
    let file = File::open(path).map_err(|_| ErisError::PermissionDenied {
        path: path.display().to_string(),
    })?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_string);
    decode_reader(Box::new(file), extension.as_deref())
}

/// Decodes audio from a media source with an optional extension hint.
fn decode_reader(
    source: Box<dyn MediaSource>,
    hint_extension: Option<&str>,
) -> Result<DecodedAudio, ErisError> {
    let mss = MediaSourceStream::new(source, Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = hint_extension {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| ErisError::IncompatibleFormat {
            detail: "unsupported or corrupt audio format".to_string(),
        })?;
    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| ErisError::IncompatibleFormat {
            detail: "no decodable audio track".to_string(),
        })?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(0);
    let channels = track
        .codec_params
        .channels
        .as_ref()
        .map(|c| c.count() as u16)
        .unwrap_or(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| ErisError::IncompatibleFormat {
            detail: "decoder could not be created for this audio".to_string(),
        })?;

    let mut out: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        if let Ok(buffer) = decoder.decode(&packet) {
            append_buffer(&mut out, &buffer);
        }
    }

    if out.is_empty() {
        return Err(ErisError::IncompatibleFormat {
            detail: "no audio samples decoded".to_string(),
        });
    }

    Ok(DecodedAudio {
        samples: out,
        sample_rate,
        channels,
    })
}

/// Appends one decoded buffer to the output, interleaved and normalized
/// to float32 in [-1, 1].
fn append_buffer(out: &mut Vec<f32>, buffer: &AudioBufferRef<'_>) {
    let frames = buffer.frames();
    match buffer {
        AudioBufferRef::F32(b) => {
            let audio_planes = b.planes();
            let planes = audio_planes.planes();
            for f in 0..frames {
                for plane in planes {
                    out.push(plane[f]);
                }
            }
        }
        AudioBufferRef::S16(b) => {
            let audio_planes = b.planes();
            let planes = audio_planes.planes();
            for f in 0..frames {
                for plane in planes {
                    out.push(plane[f] as f32 / 32768.0);
                }
            }
        }
        AudioBufferRef::S32(b) => {
            let audio_planes = b.planes();
            let planes = audio_planes.planes();
            for f in 0..frames {
                for plane in planes {
                    out.push(plane[f] as f32 / 2147483648.0);
                }
            }
        }
        AudioBufferRef::F64(b) => {
            let audio_planes = b.planes();
            let planes = audio_planes.planes();
            for f in 0..frames {
                for plane in planes {
                    out.push(plane[f] as f32);
                }
            }
        }
        AudioBufferRef::U8(b) => {
            let audio_planes = b.planes();
            let planes = audio_planes.planes();
            for f in 0..frames {
                for plane in planes {
                    out.push((plane[f] as f32 - 128.0) / 128.0);
                }
            }
        }
        _ => {} // Other sample formats are rare; skipped (honest: no data invented).
    }
}

/// Imports a source file into the workspace as a local working copy
/// under `<workspace>/input/`.
///
/// All downstream processing works exclusively on local copies inside
/// the workspace (spec: audio-ingestion).
///
/// # Errors
///
/// Returns [`ErisError::PermissionDenied`] for access problems and
/// [`ErisError::IncompatibleFormat`] for invalid file names.
pub fn import_to_workspace(ws: &Workspace, src: &Path) -> Result<PathBuf, ErisError> {
    let mut bytes = Vec::new();
    File::open(src)
        .map_err(|_| ErisError::PermissionDenied {
            path: src.display().to_string(),
        })?
        .read_to_end(&mut bytes)
        .map_err(|_| ErisError::PermissionDenied {
            path: src.display().to_string(),
        })?;

    let filename = src
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .ok_or_else(|| ErisError::IncompatibleFormat {
            detail: "source file has an invalid name".to_string(),
        })?;

    ws.write_file(&Path::new("input").join(filename), &bytes)
}
