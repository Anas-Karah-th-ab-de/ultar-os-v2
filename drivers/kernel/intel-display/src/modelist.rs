//! The list of modes a person can choose (settings, `anzeige`) and the choice of one timing for
//! a wish of size and refresh rate. EDID lists the preferred timing first; the list keeps that
//! order and drops timings that look the same to a person (same size, refresh within 0.05 Hz).

use crate::mode::Timing;
use alloc::vec::Vec;

/// Refresh rates closer than this (mHz) count as the same entry (59.94 and 60 Hz are two).
pub const SAME_RATE_MHZ: u32 = 50;

/// One entry of the list: width, height, refresh rate in mHz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Refresh rate in thousandths of a hertz.
    pub refresh_mhz: u32,
}

impl Entry {
    /// The entry of `t`.
    pub fn of(t: &Timing) -> Entry {
        Entry {
            width: u32::from(t.hdisplay),
            height: u32::from(t.vdisplay),
            refresh_mhz: t.refresh_mhz(),
        }
    }

    fn same(&self, o: &Entry) -> bool {
        (self.width, self.height) == (o.width, o.height)
            && self.refresh_mhz.abs_diff(o.refresh_mhz) < SAME_RATE_MHZ
    }
}

/// The modes as a person sees them, in the order of `modes` (preferred first).
pub fn entries(modes: &[Timing]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for e in modes.iter().map(Entry::of) {
        if !out.iter().any(|o| o.same(&e)) {
            out.push(e);
        }
    }
    out
}

/// The timing for `width`×`height` at `refresh_mhz` (0 = the first of that size, which is the
/// preferred one when the monitor has it in that size): the closest refresh rate of that size.
pub fn pick(modes: &[Timing], width: u32, height: u32, refresh_mhz: u32) -> Option<Timing> {
    let sized = modes
        .iter()
        .filter(|t| (u32::from(t.hdisplay), u32::from(t.vdisplay)) == (width, height));
    if refresh_mhz == 0 {
        return sized.copied().next();
    }
    // the first of equally close ones (min_by_key keeps the first minimum)
    sized
        .min_by_key(|t| t.refresh_mhz().abs_diff(refresh_mhz))
        .copied()
}

/// The line `/proc/ultar/anzeige` lists the modes in: `1920x1080@60000 1280x1024@75025 …`.
pub fn line(entries: &[Entry]) -> alloc::string::String {
    use core::fmt::Write;
    let mut s = alloc::string::String::new();
    for (i, e) in entries.iter().enumerate() {
        let sep = if i == 0 { "" } else { " " };
        let _ = write!(s, "{sep}{}x{}@{}", e.width, e.height, e.refresh_mhz);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::fhd;

    fn at(t: Timing, w: u16, h: u16, clock: u32) -> Timing {
        Timing {
            hdisplay: w,
            vdisplay: h,
            clock,
            ..t
        }
    }

    #[test]
    fn the_list_keeps_the_order_and_drops_look_alikes() {
        let a = fhd(); // 60 Hz
        let a2 = Timing { flags: 0, ..a }; // same picture, other sync polarity
        let b = at(a, 1920, 1080, 148_352); // 59.94 Hz: its own entry
        let c = at(a, 1280, 720, 74_250);
        let l = entries(&[a, a2, b, c]);
        assert_eq!(l.len(), 3);
        assert_eq!(
            l[0],
            Entry {
                width: 1920,
                height: 1080,
                refresh_mhz: 60_000
            }
        );
        assert_eq!(l[1].refresh_mhz, 59_940);
        assert_eq!((l[2].width, l[2].height), (1280, 720));
        assert!(entries(&[]).is_empty());
    }

    #[test]
    fn the_closest_rate_of_the_size_is_picked() {
        let a = fhd();
        let b = at(a, 1920, 1080, 148_352);
        let c = at(a, 1280, 720, 74_250);
        let modes = [a, b, c];
        assert_eq!(pick(&modes, 1920, 1080, 0), Some(a));
        assert_eq!(pick(&modes, 1920, 1080, 59_940), Some(b));
        assert_eq!(pick(&modes, 1920, 1080, 75_000), Some(a));
        assert_eq!(pick(&modes, 1280, 720, 0), Some(c));
        assert_eq!(pick(&modes, 800, 600, 0), None);
        assert_eq!(pick(&[], 1920, 1080, 60_000), None);
    }

    #[test]
    fn the_line_lists_every_entry() {
        let l = entries(&[fhd(), at(fhd(), 1280, 720, 74_250)]);
        assert_eq!(line(&l), "1920x1080@60000 1280x720@30000");
        assert_eq!(line(&[]), "");
    }
}
