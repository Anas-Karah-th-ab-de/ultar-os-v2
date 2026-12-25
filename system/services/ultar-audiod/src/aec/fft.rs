//! The transform of the echo canceller: radix-2, one size, for real signals.

use super::BLOCK;

/// Size of the transform (two blocks).
pub(super) const N: usize = 2 * BLOCK;
/// Bins of the spectrum of a real signal.
pub(super) const BINS: usize = N / 2 + 1;

/// The FFT of one size (radix-2, in place).
pub(super) struct Fft {
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

/// The spectrum of a real signal, up to half the rate.
#[derive(Clone)]
pub(super) struct Spectrum {
    pub(super) re: [f32; BINS],
    pub(super) im: [f32; BINS],
}

impl Spectrum {
    pub(super) const ZERO: Spectrum = Spectrum {
        re: [0.0; BINS],
        im: [0.0; BINS],
    };

    /// Adds the product of two spectra (one filtered with the other).
    pub(super) fn add_product(&mut self, a: &Spectrum, b: &Spectrum) {
        for k in 0..BINS {
            self.re[k] += a.re[k] * b.re[k] - a.im[k] * b.im[k];
            self.im[k] += a.re[k] * b.im[k] + a.im[k] * b.re[k];
        }
    }

    /// The power in bin `k`.
    pub(super) fn power(&self, k: usize) -> f32 {
        self.re[k] * self.re[k] + self.im[k] * self.im[k]
    }

    /// The power of all bins.
    pub(super) fn energy(&self) -> f32 {
        (0..BINS).map(|k| self.power(k)).sum()
    }
}

impl Fft {
    pub(super) fn new() -> Self {
        let bits = N.trailing_zeros();
        let rev = (0..N)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        let (cos, sin) = (0..N / 2)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / N as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .unzip();
        Self { cos, sin, rev }
    }

    /// Forward transform; with `inverse` the inverse including the factor 1/N.
    fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        for i in 0..N {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= N {
            let half = len / 2;
            let stride = N / len;
            for start in (0..N).step_by(len) {
                for k in 0..half {
                    let (wr, mut wi) = (self.cos[k * stride], self.sin[k * stride]);
                    if inverse {
                        wi = -wi;
                    }
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        if inverse {
            let s = 1.0 / N as f32;
            re.iter_mut().for_each(|v| *v *= s);
            im.iter_mut().for_each(|v| *v *= s);
        }
    }

    /// The spectrum of `x`.
    pub(super) fn spectrum(&self, x: &[f32; N]) -> Spectrum {
        let (mut re, mut im) = (*x, [0.0f32; N]);
        self.run(&mut re, &mut im, false);
        let mut out = Spectrum::ZERO;
        out.re.copy_from_slice(&re[..BINS]);
        out.im.copy_from_slice(&im[..BINS]);
        out
    }

    /// The signal of a spectrum.
    pub(super) fn signal(&self, s: &Spectrum) -> [f32; N] {
        let (mut re, mut im) = ([0.0f32; N], [0.0f32; N]);
        re[..BINS].copy_from_slice(&s.re);
        im[..BINS].copy_from_slice(&s.im);
        for k in 1..N / 2 {
            re[N - k] = s.re[k];
            im[N - k] = -s.im[k];
        }
        self.run(&mut re, &mut im, true);
        re
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fft_inverts_itself_and_finds_a_tone() {
        let fft = Fft::new();
        let mut re: Vec<f32> = (0..N)
            .map(|i| (2.0 * std::f32::consts::PI * 8.0 * i as f32 / N as f32).cos())
            .collect();
        let mut im = vec![0.0f32; N];
        let orig = re.clone();
        fft.run(&mut re, &mut im, false);
        let (peak, _) = re
            .iter()
            .enumerate()
            .take(N / 2)
            .fold((0, 0.0f32), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
        assert_eq!(peak, 8);
        assert!((re[8] - N as f32 / 2.0).abs() < 1e-2);
        fft.run(&mut re, &mut im, true);
        assert!(re.iter().zip(&orig).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn the_half_spectrum_gives_the_signal_back() {
        let fft = Fft::new();
        let mut x = [0.0f32; N];
        for (i, v) in x.iter_mut().enumerate() {
            *v = (i as f32 * 0.7).sin() + 0.3 * (i as f32 * 2.9).cos();
        }
        let back = fft.signal(&fft.spectrum(&x));
        assert!(back.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-4));
    }
}
