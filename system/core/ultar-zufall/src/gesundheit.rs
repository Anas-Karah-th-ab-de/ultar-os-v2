//! Health tests of the timing-jitter source (NIST SP 800-90B §4.3/§4.4) and the conservative
//! credit of its samples.
//!
//! A **sample** is one raw noise value of the source: in the kernel the difference of two time
//! stamp counter readings around a short, data-dependent piece of memory work. The tests look at
//! these raw values, before anything is hashed.
//!
//! **Assumed min-entropy** for the cutoffs: [`H_PROBE`] = 0.5 bit per sample. That is the
//! assessment the tests defend: a source that gives clearly less is caught. The cutoffs follow
//! §4.4.1/§4.4.2 with a false-alarm probability α = 2^-20 per test:
//!
//! * **Repetition Count Test**: C = 1 + ⌈−log2(α) / H⌉ = 1 + ⌈20 / 0.5⌉ = **41** identical samples
//!   in a row fail ([`RCT_CUTOFF`]).
//! * **Adaptive Proportion Test**: window W = 512 (the size for non-binary sources), C = 1 +
//!   CRITBINOM(W, 2^−H, 1 − α) = **410**: the first sample of a window seen 410 times in that
//!   window fails ([`APT_FENSTER`], [`APT_CUTOFF`]; the test below recomputes it).
//! * **Start-up test**: both tests over the first [`START_PROBEN`] = 1024 samples after the start
//!   and after every failure; these samples go into the hash but get no credit.
//!
//! **Credit**: 1 bit per [`PROBEN_JE_BIT`] = 16 samples that passed, i.e. 1/16 bit per sample -
//! eight times less than the 0.5 bit the cutoffs defend (overcollection factor 8). A seeding of
//! 256 bits from jitter alone thus takes 4096 tested samples after the start-up test.
//!
//! **Failure**: the samples of the running collection are discarded (no hash, no credit) and the
//! start-up test runs again before the next sample counts. After [`MAX_AUSFAELLE`] failures since
//! the start the source is off for good ([`Ausfall::Abgeschaltet`]): a source that fails more than
//! once at α = 2^-20 is broken, and retrying until it passes would select the samples that pass.

use crate::sha256::sha256;

/// Min-entropy per sample (bits) that the cutoffs are computed for (documentation; 0.5).
pub const H_PROBE: f32 = 0.5;
/// Repetition Count Test: this many identical samples in a row fail (α = 2^-20, H = 0.5).
pub const RCT_CUTOFF: u32 = 41;
/// Adaptive Proportion Test: window size (non-binary source).
pub const APT_FENSTER: u32 = 512;
/// Adaptive Proportion Test: this many copies of the window's first sample in the window fail.
pub const APT_CUTOFF: u32 = 410;
/// Samples of the start-up test (no credit).
pub const START_PROBEN: u32 = 1024;
/// Samples per credited bit (1/16 bit per sample).
pub const PROBEN_JE_BIT: u32 = 16;
/// Failures after which the source is off until the next start.
pub const MAX_AUSFAELLE: u32 = 3;

/// Why the jitter source gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ausfall {
    /// Repetition Count Test failed ([`RCT_CUTOFF`] identical samples in a row).
    Wiederholung,
    /// Adaptive Proportion Test failed (one value too often in a window of [`APT_FENSTER`]).
    Anteil,
    /// The source failed [`MAX_AUSFAELLE`] times and is off until the next start.
    Abgeschaltet,
}

/// The state of the continuous health tests of one noise source.
#[derive(Debug, Clone)]
pub struct Gesundheit {
    rct_wert: u64,
    rct_zahl: u32,
    apt_wert: u64,
    apt_zahl: u32,
    apt_i: u32,
    start_rest: u32,
    ausfaelle: u32,
}

impl Default for Gesundheit {
    fn default() -> Self {
        Self::neu()
    }
}

impl Gesundheit {
    /// A source that has not run its start-up test yet.
    pub const fn neu() -> Self {
        Self {
            rct_wert: 0,
            rct_zahl: 0,
            apt_wert: 0,
            apt_zahl: 0,
            apt_i: 0,
            start_rest: START_PROBEN,
            ausfaelle: 0,
        }
    }

    /// Whether the source is off for good (too many failures).
    pub fn abgeschaltet(&self) -> bool {
        self.ausfaelle >= MAX_AUSFAELLE
    }

    /// Failures since the start.
    pub fn ausfaelle(&self) -> u32 {
        self.ausfaelle
    }

    /// Whether the start-up test has passed (and no failure came after it).
    pub fn gestartet(&self) -> bool {
        self.start_rest == 0
    }

    /// Tests one raw sample. `Ok(true)`: passed and may be credited; `Ok(false)`: passed, but part
    /// of the start-up test (no credit); `Err`: a test failed (the state is reset to a new start-up
    /// test) or the source is off.
    pub fn probe(&mut self, x: u64) -> Result<bool, Ausfall> {
        if self.abgeschaltet() {
            return Err(Ausfall::Abgeschaltet);
        }
        // Repetition Count Test (§4.4.1)
        if self.rct_zahl > 0 && x == self.rct_wert {
            self.rct_zahl += 1;
            if self.rct_zahl >= RCT_CUTOFF {
                return Err(self.fehler(Ausfall::Wiederholung));
            }
        } else {
            self.rct_wert = x;
            self.rct_zahl = 1;
        }
        // Adaptive Proportion Test (§4.4.2)
        if self.apt_i == 0 {
            self.apt_wert = x;
            self.apt_zahl = 1;
        } else if x == self.apt_wert {
            self.apt_zahl += 1;
            if self.apt_zahl >= APT_CUTOFF {
                return Err(self.fehler(Ausfall::Anteil));
            }
        }
        self.apt_i = (self.apt_i + 1) % APT_FENSTER;
        if self.start_rest > 0 {
            self.start_rest -= 1;
            return Ok(false);
        }
        Ok(true)
    }

    fn fehler(&mut self, a: Ausfall) -> Ausfall {
        let ausfaelle = self.ausfaelle + 1;
        *self = Self::neu();
        self.ausfaelle = ausfaelle;
        if self.abgeschaltet() {
            Ausfall::Abgeschaltet
        } else {
            a
        }
    }
}

/// Collects samples from `probe` through the health tests until `bits` bits can be credited
/// (`bits` × [`PROBEN_JE_BIT`] samples after the start-up test). Returns the SHA-256 chain over all
/// samples of this collection (start-up samples included) and the credited bits. On a failed test
/// the samples are discarded and the failure is returned: nothing of them may go into the pool.
pub fn jitter_sammeln(
    g: &mut Gesundheit,
    bits: u32,
    mut probe: impl FnMut() -> u64,
) -> Result<([u8; 32], u32), Ausfall> {
    if g.abgeschaltet() {
        return Err(Ausfall::Abgeschaltet);
    }
    let ziel = bits.saturating_mul(PROBEN_JE_BIT);
    let mut gut = 0u32;
    let mut h = [0u8; 32];
    let mut buf = [0u8; 512];
    let mut fill = 0usize;
    while gut < ziel {
        let x = probe();
        if g.probe(x)? {
            gut += 1;
        }
        buf[fill..fill + 8].copy_from_slice(&x.to_le_bytes());
        fill += 8;
        if fill == buf.len() {
            h = sha256(&[b"ultar-zufall-jitter", &h, &buf]);
            fill = 0;
        }
    }
    h = sha256(&[b"ultar-zufall-jitter", &h, &buf[..fill]]);
    buf.fill(0);
    Ok((h, gut / PROBEN_JE_BIT))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A good source for the tests: xorshift64* (uniform over u64).
    struct Gut(u64);
    impl Gut {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
    }

    fn critbinom(w: u32, p: f64, alpha: f64) -> u32 {
        // smallest k with P(X <= k) >= 1 - alpha, X ~ B(w, p); in log space against underflow
        let ln_fact = |n: u32| (1..=n).map(|i| (i as f64).ln()).sum::<f64>();
        let mut cum = 0.0;
        for k in 0..=w {
            let ln = ln_fact(w) - ln_fact(k) - ln_fact(w - k)
                + k as f64 * p.ln()
                + (w - k) as f64 * (1.0 - p).ln();
            cum += ln.exp();
            if cum >= 1.0 - alpha {
                return k;
            }
        }
        w
    }

    #[test]
    fn the_cutoffs_follow_sp_800_90b() {
        let h = H_PROBE as f64;
        let alpha = 2f64.powi(-20);
        assert_eq!(RCT_CUTOFF, 1 + (-alpha.log2() / h).ceil() as u32);
        assert_eq!(APT_CUTOFF, 1 + critbinom(APT_FENSTER, 2f64.powf(-h), alpha));
        const { assert!(START_PROBEN >= 1024) };
        // credit far below the assumed min-entropy
        assert!(1.0 / (PROBEN_JE_BIT as f64) <= h / 8.0);
    }

    #[test]
    fn a_constant_source_fails_the_repetition_count_test() {
        let mut g = Gesundheit::neu();
        assert_eq!(
            jitter_sammeln(&mut g, 256, || 37),
            Err(Ausfall::Wiederholung)
        );
        assert_eq!(g.ausfaelle(), 1);
        assert!(!g.gestartet());
        // exactly at the cutoff: 40 in a row pass, the 41st fails
        let mut g = Gesundheit::neu();
        for _ in 0..RCT_CUTOFF - 1 {
            assert!(g.probe(5).is_ok());
        }
        assert_eq!(g.probe(5), Err(Ausfall::Wiederholung));
    }

    #[test]
    fn a_strongly_biased_source_fails_the_adaptive_proportion_test() {
        // 17 of every 18 samples the same value (94 %), never 41 in a row: only the APT can see it
        let mut i = 0u64;
        let mut g = Gesundheit::neu();
        let r = jitter_sammeln(&mut g, 256, || {
            i += 1;
            if i.is_multiple_of(18) {
                1000 + i
            } else {
                42
            }
        });
        assert_eq!(r, Err(Ausfall::Anteil));
        // 80 % of one value and runs below the RCT cutoff: also caught (cutoff 410/512)
        let mut i = 0u64;
        let mut g = Gesundheit::neu();
        let r = jitter_sammeln(&mut g, 256, || {
            i += 1;
            if i.is_multiple_of(5) {
                1000 + i
            } else {
                42
            }
        });
        assert_eq!(r, Err(Ausfall::Anteil));
    }

    #[test]
    fn good_sources_pass_and_are_credited_conservatively() {
        let mut g = Gesundheit::neu();
        let mut s = Gut(0x1234_5678);
        let mut n = 0u32;
        let (h, bits) = jitter_sammeln(&mut g, 256, || {
            n += 1;
            s.next()
        })
        .unwrap();
        assert_eq!(bits, 256);
        // start-up samples are tested but not credited; 16 samples per bit
        assert_eq!(n, START_PROBEN + 256 * PROBEN_JE_BIT);
        assert_ne!(h, [0; 32]);
        assert!(g.gestartet());
        // the next collection needs no new start-up test
        let mut n = 0u32;
        jitter_sammeln(&mut g, 16, || {
            n += 1;
            s.next()
        })
        .unwrap();
        assert_eq!(n, 16 * PROBEN_JE_BIT);

        // a source with only 8 values (3 bits per sample) and one with 2 values (1 bit) also pass
        for werte in [8u64, 2] {
            let mut g = Gesundheit::neu();
            let mut s = Gut(99 + werte);
            assert_eq!(
                jitter_sammeln(&mut g, 256, || s.next() % werte).map(|r| r.1),
                Ok(256),
                "{werte} values"
            );
        }
    }

    #[test]
    fn a_failure_discards_and_needs_a_new_start_up_test_and_three_switch_it_off() {
        let mut g = Gesundheit::neu();
        let mut s = Gut(7);
        jitter_sammeln(&mut g, 8, || s.next()).unwrap();
        // the source gets stuck in the middle of a collection
        let mut n = 0u32;
        let r = jitter_sammeln(&mut g, 256, || {
            n += 1;
            if n > 100 {
                9
            } else {
                s.next()
            }
        });
        assert_eq!(r, Err(Ausfall::Wiederholung));
        assert!(!g.gestartet());
        // working again: the start-up test runs first, without credit
        let mut n = 0u32;
        let (_, bits) = jitter_sammeln(&mut g, 1, || {
            n += 1;
            s.next()
        })
        .unwrap();
        assert_eq!((bits, n), (1, START_PROBEN + PROBEN_JE_BIT));
        // two more failures: off for good, also for a good source
        assert_eq!(jitter_sammeln(&mut g, 8, || 3), Err(Ausfall::Wiederholung));
        assert_eq!(jitter_sammeln(&mut g, 8, || 3), Err(Ausfall::Abgeschaltet));
        assert!(g.abgeschaltet());
        assert_eq!(
            jitter_sammeln(&mut g, 1, || s.next()),
            Err(Ausfall::Abgeschaltet)
        );
    }
}
