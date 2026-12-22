//! Reconstruction fidelity: the sum of the exported stems plus `Other`
//! must reconstruct the mix with the smallest possible error.

use crate::stage::{Mix, Stem};

/// Relative L2 reconstruction error: `||recon - mix|| / ||mix||`.
///
/// `recon` = sum of `stems` plus `other` (when present), sample-aligned
/// to the mix. Returns a value in [0, +inf); 0 = perfect reconstruction
/// (float noise aside).
#[must_use]
pub fn reconstruction_error(mix: &Mix, stems: &[&Stem], other: Option<&Stem>) -> f64 {
    let ch = usize::from(mix.channels);
    let frames = mix.frames();
    if frames == 0 {
        return 0.0;
    }

    let mut recon = vec![0.0f64; frames * ch];
    let mut mix_energy = 0.0f64;

    for &m in mix.samples.iter() {
        mix_energy += (m as f64) * (m as f64);
    }

    let all: Vec<&Stem> = match other {
        Some(o) => stems.iter().copied().chain(std::iter::once(o)).collect(),
        None => stems.to_vec(),
    };

    for stem in &all {
        if stem.channels != mix.channels || stem.sample_rate != mix.sample_rate {
            continue;
        }
        let sframes = stem.frames();
        for f in 0..frames.min(sframes) {
            for c in 0..ch {
                recon[f * ch + c] += stem.samples[f * ch + c] as f64;
            }
        }
    }

    let mut err = 0.0f64;
    for (i, &r) in recon.iter().enumerate() {
        let d = r - mix.samples[i] as f64;
        err += d * d;
    }

    let denominator = mix_energy.max(1e-12);
    (err / denominator).sqrt()
}
