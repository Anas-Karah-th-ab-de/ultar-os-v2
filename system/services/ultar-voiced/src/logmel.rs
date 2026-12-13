//! The log-mel spectrogram whisper reads: 30 s of 16 kHz audio as `mel` × 3000 values.
//!
//! The same chain as whisper's own feature extractor: the clip is cut or padded with silence
//! to 30 s, framed with a periodic Hann window of 400 samples every 160 (centred, reflected at
//! the edges), the power spectrum of 201 bins goes through a Slaney mel filterbank, then
//! `log10`, clamped to 8 below the maximum, and scaled as `(x + 4) / 4`. Frames that only see
//! the padding are silent and are not transformed.

use std::f64::consts::PI;

/// Sample rate whisper expects.
pub const RATE: u32 = 16_000;
/// Samples in one window (30 s).
pub const SAMPLES: usize = 480_000;
/// Frames in one window.
pub const FRAMES: usize = 3_000;
const N_FFT: usize = 400;
const HOP: usize = 160;
const BINS: usize = N_FFT / 2 + 1;

fn hz_to_mel(f: f64) -> f64 {
    if f >= 1000.0 {
        15.0 + (f / 1000.0).ln() / (6.4f64.ln() / 27.0)
    } else {
        3.0 * f / 200.0
    }
}

fn mel_to_hz(m: f64) -> f64 {
    if m >= 15.0 {
        1000.0 * ((6.4f64.ln() / 27.0) * (m - 15.0)).exp()
    } else {
        200.0 * m / 3.0
    }
}

/// The Slaney-normalised mel filterbank, `mel` rows of [`BINS`] weights.
fn filterbank(mel: usize) -> Vec<f32> {
    let top = hz_to_mel(f64::from(RATE) / 2.0);
    let points: Vec<f64> = (0..mel + 2)
        .map(|i| mel_to_hz(top * i as f64 / (mel + 1) as f64))
        .collect();
    let mut w = vec![0f32; mel * BINS];
    for m in 0..mel {
        let (lo, mid, hi) = (points[m], points[m + 1], points[m + 2]);
        let norm = 2.0 / (hi - lo);
        for b in 0..BINS {
            let f = f64::from(RATE) / 2.0 * b as f64 / (BINS - 1) as f64;
            let up = (f - lo) / (mid - lo);
            let down = (hi - f) / (hi - mid);
            w[m * BINS + b] = (up.min(down).max(0.0) * norm) as f32;
        }
    }
    w
}

/// Precomputed tables for one filterbank size.
pub struct LogMel {
    mel: usize,
    filters: Vec<f32>,
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl LogMel {
    /// Tables for `mel` filters (80 for whisper up to large-v2, 128 for large-v3).
    pub fn new(mel: usize) -> Self {
        let window = (0..N_FFT)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / N_FFT as f64).cos()) as f32)
            .collect();
        let mut cos = vec![0f32; BINS * N_FFT];
        let mut sin = vec![0f32; BINS * N_FFT];
        for k in 0..BINS {
            for n in 0..N_FFT {
                let a = 2.0 * PI * ((k * n) % N_FFT) as f64 / N_FFT as f64;
                cos[k * N_FFT + n] = a.cos() as f32;
                sin[k * N_FFT + n] = a.sin() as f32;
            }
        }
        Self {
            mel,
            filters: filterbank(mel),
            window,
            cos,
            sin,
        }
    }

    /// Number of mel filters.
    pub fn mel(&self) -> usize {
        self.mel
    }

    /// The spectrogram of up to 30 s of 16 kHz samples in [-1, 1], row-major `mel` × [`FRAMES`].
    pub fn compute(&self, samples: &[f32]) -> Vec<f32> {
        let n = samples.len().min(SAMPLES);
        let x = &samples[..n];
        // the padded signal: 200 reflected samples, the clip, silence up to 30 s, 200 reflected
        let at = |i: isize| -> f32 {
            let j = if i < 0 { -i } else { i } as usize;
            let j = if j >= SAMPLES {
                2 * (SAMPLES - 1) - j
            } else {
                j
            };
            x.get(j).copied().unwrap_or(0.0)
        };
        let active = ((n + N_FFT / 2) / HOP + 1).min(FRAMES);
        let mut out = vec![0f32; self.mel * FRAMES];
        let mut frame = [0f32; N_FFT];
        let mut power = [0f32; BINS];
        let mut top = f32::MIN;
        for t in 0..FRAMES {
            if t < active {
                for (i, f) in frame.iter_mut().enumerate() {
                    *f = at((t * HOP + i) as isize - (N_FFT / 2) as isize) * self.window[i];
                }
                for (k, p) in power.iter_mut().enumerate() {
                    let (c, s) = (
                        &self.cos[k * N_FFT..(k + 1) * N_FFT],
                        &self.sin[k * N_FFT..(k + 1) * N_FFT],
                    );
                    let (mut re, mut im) = (0f32, 0f32);
                    for i in 0..N_FFT {
                        re += frame[i] * c[i];
                        im += frame[i] * s[i];
                    }
                    *p = re * re + im * im;
                }
            } else {
                power = [0f32; BINS];
            }
            for m in 0..self.mel {
                let w = &self.filters[m * BINS..(m + 1) * BINS];
                let e: f32 = w.iter().zip(&power).map(|(a, b)| a * b).sum();
                let v = e.max(1e-10).log10();
                out[m * FRAMES + t] = v;
                top = top.max(v);
            }
        }
        for v in &mut out {
            *v = (v.max(top - 8.0) + 4.0) / 4.0;
        }
        out
    }
}

/// Linear resampling of PCM16 to [`RATE`], as floats in [-1, 1].
pub fn to_16k(pcm16: &[i16], rate: u32) -> Vec<f32> {
    let x: Vec<f32> = pcm16.iter().map(|&s| f32::from(s) / 32_768.0).collect();
    if rate == RATE || x.is_empty() || rate == 0 {
        return x;
    }
    let step = rate as f32 / RATE as f32;
    let count = (x.len() as f32 / step) as usize;
    (0..count)
        .map(|n| {
            let pos = n as f32 * step;
            let i = (pos as usize).min(x.len() - 1);
            let frac = pos - i as f32;
            let next = x.get(i + 1).copied().unwrap_or(x[i]);
            x[i] * (1.0 - frac) + next * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_cover_the_band_and_peak_in_order() {
        let f = filterbank(80);
        let peaks: Vec<usize> = (0..80)
            .map(|m| {
                let row = &f[m * BINS..(m + 1) * BINS];
                (0..BINS)
                    .max_by(|&a, &b| row[a].total_cmp(&row[b]))
                    .unwrap()
            })
            .collect();
        assert!(peaks.windows(2).all(|w| w[0] <= w[1]));
        assert!(f.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn a_tone_lights_its_band_and_silence_is_flat() {
        let lm = LogMel::new(80);
        let tone: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / 16_000.0).sin() * 0.5)
            .collect();
        let s = lm.compute(&tone);
        assert_eq!(s.len(), 80 * FRAMES);
        let t = 50; // inside the tone
        let best = (0..80)
            .max_by(|&a, &b| s[a * FRAMES + t].total_cmp(&s[b * FRAMES + t]))
            .unwrap();
        let hz = mel_to_hz(hz_to_mel(8_000.0) * (best + 1) as f64 / 81.0);
        assert!((800.0..1_250.0).contains(&hz), "band {best} at {hz} Hz");
        // after the clip everything is the floor: max - 8 scaled
        let floor = s[2 * FRAMES + 2_000];
        assert!((s[40 * FRAMES + 2_999] - floor).abs() < 1e-6);
        let silent = lm.compute(&[]);
        assert!(silent.iter().all(|v| (v - silent[0]).abs() < 1e-6));
    }

    #[test]
    fn resampling_keeps_the_duration() {
        assert_eq!(to_16k(&[0; 32_000], 32_000).len(), 16_000);
        assert_eq!(to_16k(&[100; 10], 16_000).len(), 10);
        assert!(to_16k(&[], 48_000).is_empty());
    }
}
