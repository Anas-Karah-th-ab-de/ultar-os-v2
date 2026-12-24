//! The AVI infoframe of an HDMI output (CTA-861, 6.4): tells the sink what the picture is – RGB, not to be
//! enlarged past its edges (overscan), the aspect ratio, and that black is 0 and white 255. Without it
//! many television sets cut the edges off, and take RGB in a television mode for "limited range" (black at 16):
//! the dark tones are lost.
//!
//! The registers (`HSW_TVIDEO_DIP_CTL`, `_AVI_DATA`), the hole at byte 3 of the buffer and the order (all
//! frames off, data, frame on, before the transcoder function) are those of Linux' `hsw_set_infoframes`
//! and `hsw_write_infoframe` (MIT).

use crate::hw::Hw;
use crate::mode::Timing;
use crate::regs::trans;

/// `HSW_TVIDEO_DIP_CTL`: which infoframes the transcoder sends.
pub const fn ctl(t: u8) -> u32 {
    trans(t, 0x200)
}
/// First data word of the AVI infoframe ([`WORDS`] of them).
pub const fn avi_data(t: u8) -> u32 {
    trans(t, 0x220)
}
/// The transcoder sends the AVI infoframe with every frame.
pub const ENABLE_AVI: u32 = 1 << 12;
/// Every infoframe the control register knows (VSC, GCP, AVI, vendor, GMP, SPD, DRM, adaptive sync).
const ENABLE_ALL: u32 =
    1 << 28 | 1 << 23 | 1 << 20 | 1 << 16 | ENABLE_AVI | 1 << 8 | 1 << 4 | 1;
/// Words of one infoframe buffer (32 bytes).
const WORDS: usize = 8;

/// Header (type, version, length), checksum and 13 bytes of an AVI infoframe.
pub type Avi = [u8; 17];

/// Television modes (CTA-861 video identification codes) by their exact timing: code, pixel clock in
/// kHz, active and total width, active and total height, 4:3 instead of 16:9.
const CODES: [(u8, u32, u16, u16, u16, u16, bool); 12] = [
    (1, 25_175, 640, 800, 480, 525, true),
    (3, 27_000, 720, 858, 480, 525, false),
    (4, 74_250, 1280, 1650, 720, 750, false),
    (16, 148_500, 1920, 2200, 1080, 1125, false),
    (18, 27_000, 720, 864, 576, 625, false),
    (19, 74_250, 1280, 1980, 720, 750, false),
    (31, 148_500, 1920, 2640, 1080, 1125, false),
    (32, 74_250, 1920, 2750, 1080, 1125, false),
    (33, 74_250, 1920, 2640, 1080, 1125, false),
    (34, 74_250, 1920, 2200, 1080, 1125, false),
    (63, 297_000, 1920, 2200, 1080, 1125, false),
    (64, 297_000, 1920, 2640, 1080, 1125, false),
];

/// The television mode `t` is (0: none, a computer mode), and whether it is a 4:3 picture. The clock may be
/// off by the factor 1000/1001 (59.94 instead of 60 pictures).
fn code(t: &Timing) -> (u8, bool) {
    let same = |c: &&(u8, u32, u16, u16, u16, u16, bool)| {
        t.clock.abs_diff(c.1) <= c.1 / 500
            && (t.hdisplay, t.htotal, t.vdisplay, t.vtotal) == (c.2, c.3, c.4, c.5)
    };
    CODES.iter().find(same).map_or((0, false), |c| (c.0, c.6))
}

/// The AVI infoframe for `t`: RGB, underscan. `range`: the sink's EDID says that it follows the
/// quantization range named here (`edid::rgb_range_selectable`); to another sink a source must not name
/// the full range, so the field stays "default".
pub fn avi(t: &Timing, range: bool) -> Avi {
    let (vic, narrow) = code(t);
    let mut f: Avi = [0; 17];
    (f[0], f[1], f[2]) = (0x82, 2, 13);
    f[4] = 1 << 4 | 2; // RGB, the aspect ratio below is valid, underscan
    let aspect = match (vic, narrow) {
        (0, _) => 0,
        (_, true) => 1,
        (_, false) => 2,
    };
    f[5] = aspect << 4 | 8; // the picture fills its frame
    f[6] = if range { 2 << 2 } else { 0 }; // full range
    f[7] = vic;
    f[3] = 0u8.wrapping_sub(f.iter().fold(0, |sum: u8, b| sum.wrapping_add(*b)));
    f
}

/// Sends `frame` with every picture of transcoder `t` (`None`: no infoframe at all, DVI). Only while the
/// transcoder function is off.
pub fn send<H: Hw>(hw: &mut H, t: u8, frame: Option<&Avi>) {
    let on = hw.read(ctl(t));
    if on & ENABLE_ALL != 0 {
        hw.write(ctl(t), on & !ENABLE_ALL);
        hw.read(ctl(t));
    }
    let Some(frame) = frame else { return };
    // the buffer has a hole for the error correction code at byte 3
    let mut buf = [0u8; WORDS * 4];
    buf[..3].copy_from_slice(&frame[..3]);
    buf[4..4 + frame.len() - 3].copy_from_slice(&frame[3..]);
    for (i, w) in buf.chunks_exact(4).enumerate() {
        hw.write(
            avi_data(t) + i as u32 * 4,
            u32::from_le_bytes([w[0], w[1], w[2], w[3]]),
        );
    }
    hw.rmw(ctl(t), 0, ENABLE_AVI);
    hw.read(ctl(t));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::fhd;

    #[test]
    fn full_hd_on_a_sink_that_follows_the_range() {
        let f = avi(&fhd(), true);
        assert_eq!(&f[..3], &[0x82, 0x02, 0x0d]);
        assert_eq!(&f[4..9], &[0x12, 0x28, 0x08, 16, 0]);
        assert_eq!(f.iter().fold(0u8, |a, b| a.wrapping_add(*b)), 0);
    }

    #[test]
    fn a_sink_that_does_not_say_so_is_not_told_the_range() {
        assert_eq!(avi(&fhd(), false)[6], 0);
    }

    #[test]
    fn computer_modes_have_no_code_and_no_aspect() {
        let mut t = fhd();
        t.htotal = 2080; // reduced blanking
        let f = avi(&t, true);
        assert_eq!((f[5], f[7]), (0x08, 0));
        // 59.94 pictures a second are the same television mode
        let mut t = fhd();
        t.clock = 148_352;
        assert_eq!(avi(&t, true)[7], 16);
    }

    #[test]
    fn every_code_is_found_by_its_own_timing() {
        for c in CODES {
            let t = Timing {
                clock: c.1,
                hdisplay: c.2,
                htotal: c.3,
                vdisplay: c.4,
                vtotal: c.5,
                ..fhd()
            };
            assert_eq!(code(&t), (c.0, c.6));
        }
    }
}
