//! What of the picture changed: a program that draws through `write` on `/dev/fb0` (the compositor) names the
//! lines itself, and a look only compares those. Everything else that draws – a program with the picture mapped,
//! the console, the kernel stop – says nothing: then, and once every [`WHOLE_EVERY_MS`] in any case, the whole
//! picture is compared. A still picture of 1920x1080 cost 8 MB of reading 60 times a second before (OFFEN-PLAN 4.6).

use super::{BANDS_MAX, BAND_ROWS};
use core::sync::atomic::{AtomicU64, Ordering};

/// Longest time a change nobody named stays unseen.
pub(super) const WHOLE_EVERY_MS: u64 = 1000;

const WORDS: usize = BANDS_MAX / 64;
/// One bit per band written since the last look.
static WROTE: [AtomicU64; WORDS] = [const { AtomicU64::new(0) }; WORDS];

/// Which bands a look compares.
#[derive(Clone, Copy)]
pub(super) struct Bands([u64; WORDS]);

impl Bands {
    pub(super) const ALL: Bands = Bands([u64::MAX; WORDS]);

    pub(super) fn has(&self, band: usize) -> bool {
        self.0.get(band / 64).is_some_and(|w| w & 1 << (band % 64) != 0)
    }

    /// The bands of the bytes `off..off + n` in a picture with `line` bytes per line.
    fn of(off: u64, n: u64, line: u64) -> Bands {
        let mut b = Bands([0; WORDS]);
        if n == 0 || line == 0 {
            return b;
        }
        let band = |at: u64| (at / line / u64::from(BAND_ROWS)) as usize;
        for i in band(off)..=band(off + n - 1).min(BANDS_MAX - 1) {
            b.0[i / 64] |= 1 << (i % 64);
        }
        b
    }
}

/// A program wrote `n` bytes at `off` into the first screen's picture (after the bytes are there).
pub fn wrote(off: u64, n: u64, line: u64) {
    if !super::ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    for (word, new) in WROTE.iter().zip(Bands::of(off, n, line).0) {
        if new != 0 {
            word.fetch_or(new, Ordering::Release);
        }
    }
}

/// The bands to compare now, and whether that is all of them. What was written before is taken: a write that comes
/// while the look runs sets its bit again and is seen by the next one.
pub(super) fn take(whole: bool) -> (Bands, bool) {
    let mut named = Bands([0; WORDS]);
    for (to, word) in named.0.iter_mut().zip(&WROTE) {
        *to = word.swap(0, Ordering::Acquire);
    }
    let silent = !crate::eingabe::fb_offen() || crate::memfd::fb_mapped(0);
    if whole || silent { (Bands::ALL, true) } else { (named, false) }
}
