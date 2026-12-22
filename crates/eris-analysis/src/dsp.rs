//! Baseline DSP primitives for music analysis: FFT, onset envelope,
//! tempo/beat tracking, chroma, and novelty. Pure Rust, deterministic,
//! baseline-grade — honest labeling of estimates happens in the
//! analysis layer (spec: music-analysis).

use std::f32::consts::PI;

/// Analysis frame size (samples).
pub const FRAME: usize = 1024;
/// Analysis hop size (samples).
pub const HOP: usize = 512;
/// Chroma frame size (samples): higher resolution than [`FRAME`] so
/// pitch classes are not split across FFT bins (semitone spacing at low
/// frequencies is only a few [`FRAME`]-bins wide).
pub const CHROMA_FRAME: usize = 4096;
/// Chroma hop size (samples).
pub const CHROMA_HOP: usize = 1024;

/// Hann window of length [`FRAME`].
fn hann() -> [f32; FRAME] {
    let mut w = [0.0f32; FRAME];
    for (i, v) in w.iter_mut().enumerate() {
        *v = 0.5 - 0.5 * (2.0 * PI * i as f32 / (FRAME - 1) as f32).cos();
    }
    w
}

/// In-place iterative radix-2 FFT (Cooley-Tukey).
///
/// # Panics
///
/// The input length must be a power of two.
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(
        n.is_power_of_two() && n > 0,
        "FFT length must be a power of two"
    );

    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterflies.
    let mut len = 2;
    while len <= n {
        let theta = -2.0 * PI / len as f32;
        let (wr, wi) = (theta.cos(), theta.sin());
        let half = len / 2;
        for block in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..half {
                let ur = re[block + k];
                let ui = im[block + k];
                let vr = re[block + k + half] * cr - im[block + k + half] * ci;
                let vi = re[block + k + half] * ci + im[block + k + half] * cr;
                re[block + k] = ur + vr;
                im[block + k] = ui + vi;
                re[block + k + half] = ur - vr;
                im[block + k + half] = ui - vi;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// Spectral-flux onset envelope (half-wave rectified, magnitude spectra),
/// one value per analysis hop. The final partial frame is zero-padded.
#[must_use]
pub fn onset_envelope(samples: &[f32]) -> Vec<f32> {
    let win = hann();
    let mut re = vec![0.0f32; FRAME];
    let mut im = vec![0.0f32; FRAME];
    let mut prev = vec![0.0f32; FRAME / 2];
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < samples.len() {
        re.fill(0.0);
        im.fill(0.0);
        for k in 0..FRAME {
            if let Some(&s) = samples.get(start + k) {
                re[k] = s * win[k];
            }
        }
        fft(&mut re, &mut im);
        let mut flux = 0.0f32;
        for k in 0..FRAME / 2 {
            let mag = (re[k] * re[k] + im[k] * im[k]).sqrt();
            let d = mag - prev[k];
            if d > 0.0 {
                flux += d;
            }
            prev[k] = mag;
        }
        out.push(flux);
        start += HOP;
    }
    out
}

/// Normalized autocorrelation (cosine-like, in [0, 1] for non-negative
/// input) of the envelope at a fractional lag.
pub(crate) fn autocorr(env: &[f32], lag: f32) -> f32 {
    let n = env.len();
    if n < 8 {
        return 0.0;
    }
    let lag_i = lag.floor() as usize;
    if lag_i >= n {
        return 0.0;
    }
    let frac = lag - lag.floor();
    let mut acc = 0.0f64;
    let mut ea = 0.0f64;
    let mut eb = 0.0f64;
    for i in 0..n.saturating_sub(lag_i + 1) {
        let a = env[i] as f64;
        let j = i + lag_i;
        let b = if j + 1 < n {
            (1.0 - frac as f64) * env[j] as f64 + frac as f64 * env[j + 1] as f64
        } else {
            env[j] as f64
        };
        acc += a * b;
        ea += a * a;
        eb += b * b;
    }
    if ea <= 0.0 || eb <= 0.0 {
        0.0
    } else {
        (acc / (ea.sqrt() * eb.sqrt())).max(0.0) as f32
    }
}

/// Estimated tempo (BPM) via normalized autocorrelation of the onset
/// envelope, weighted by a log-normal prior centered at 120 BPM (one
/// octave sigma) to resolve the octave ambiguity of pure
/// autocorrelation peaks. Baseline estimate; octave errors are possible
/// (recorded as a limitation by the analysis layer).
#[must_use]
pub fn estimate_tempo(envelope: &[f32], sample_rate: u32) -> f32 {
    let fps = sample_rate as f32 / HOP as f32;
    let mut best_bpm = 120.0;
    let mut best_score = f32::MIN;
    let mut bpm = 40.0;
    while bpm <= 220.0 {
        let lag = 60.0 * fps / bpm;
        let r = autocorr(envelope, lag);
        let oct = (bpm / 120.0).log2();
        let prior = (-0.5 * oct * oct).exp();
        let score = r * prior;
        if score > best_score {
            best_score = score;
            best_bpm = bpm;
        }
        bpm += 0.5;
    }
    best_bpm
}

/// Beat positions (in seconds) for the given tempo: the grid phase that
/// maximizes onset-envelope energy (fractional positions interpolated).
#[must_use]
pub fn beat_positions(envelope: &[f32], sample_rate: u32, bpm: f32) -> Vec<f32> {
    let fps = sample_rate as f32 / HOP as f32;
    let period = 60.0 * fps / bpm;
    if period < 1.0 || envelope.len() < 4 {
        return Vec::new();
    }
    // Best phase (grid offset maximizing onset energy).
    let mut best_phase = 0.0;
    let mut best_score = f32::MIN;
    let mut phase = 0.0;
    while phase < period {
        let mut score = 0.0;
        let mut t = phase;
        while (t as usize) < envelope.len() {
            let i = t as usize;
            let f = t - i as f32;
            let v = if i + 1 < envelope.len() {
                (1.0 - f) * envelope[i] + f * envelope[i + 1]
            } else {
                envelope[i]
            };
            score += v;
            t += period;
        }
        if score > best_score {
            best_score = score;
            best_phase = phase;
        }
        phase += 0.25;
    }
    let mut beats = Vec::new();
    let mut t = best_phase;
    while (t as usize) < envelope.len() {
        beats.push(t / fps);
        t += period;
    }
    beats
}

/// Per-frame chroma vectors (12 pitch classes): Hann-windowed FFT with
/// log-frequency aggregation referenced to A4 = 440 Hz. Each FFT bin's
/// energy is distributed across the two neighbouring pitch classes with
/// linear (sub-bin) weights, so a tone between bins is not misassigned
/// to a neighbouring semitone. Bins are aggregated in the C1..C8 range.
#[must_use]
pub fn chroma_frames(samples: &[f32], sample_rate: u32) -> Vec<[f32; 12]> {
    let mut win = vec![0.0f32; CHROMA_FRAME];
    for (i, v) in win.iter_mut().enumerate() {
        *v = 0.5 - 0.5 * (2.0 * PI * i as f32 / (CHROMA_FRAME - 1) as f32).cos();
    }
    let mut re = vec![0.0f32; CHROMA_FRAME];
    let mut im = vec![0.0f32; CHROMA_FRAME];
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < samples.len() {
        re.fill(0.0);
        im.fill(0.0);
        for k in 0..CHROMA_FRAME {
            if let Some(&s) = samples.get(start + k) {
                re[k] = s * win[k];
            }
        }
        fft(&mut re, &mut im);
        let mut c = [0.0f32; 12];
        for k in 1..CHROMA_FRAME / 2 {
            let f = k as f32 * sample_rate as f32 / CHROMA_FRAME as f32;
            let midi = 69.0 + 12.0 * (f / 440.0).log2();
            if (24.0..=108.0).contains(&midi) {
                let mag = (re[k] * re[k] + im[k] * im[k]).sqrt();
                let base = midi.floor() as usize;
                let frac = midi - midi.floor();
                c[base % 12] += mag * (1.0 - frac);
                c[(base + 1) % 12] += mag * frac;
            }
        }
        out.push(c);
        start += CHROMA_HOP;
    }
    out
}

/// Novelty function: log-ratio of the onset envelope to its local mean
/// (change-point saliency), one value per hop. `window_frames` is the
/// local-mean window size in frames.
#[must_use]
pub fn novelty(envelope: &[f32], window_frames: usize) -> Vec<f32> {
    let half = window_frames.max(1) / 2;
    let mut prefix = Vec::with_capacity(envelope.len() + 1);
    prefix.push(0.0);
    for &v in envelope {
        prefix.push(prefix[prefix.len() - 1] + v as f64);
    }
    let mut out = Vec::with_capacity(envelope.len());
    for i in 0..envelope.len() {
        let lo = i.saturating_sub(half);
        let hi = (i + half).min(envelope.len() - 1);
        let mean = (prefix[hi + 1] - prefix[lo]) / (hi - lo + 1) as f64;
        out.push((1.0 + envelope[i] as f64 / (mean + 1e-6)).ln() as f32);
    }
    out
}
