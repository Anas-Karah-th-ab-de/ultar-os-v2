// SPDX-License-Identifier: GPL-2.0-only
//! What a DL-3x00 chip ("EllaDock") wants around its picture: the mode set, the records that
//! open a stream and close a frame, the decoder configuration, and whole frames in the vendor's
//! codec (the codec itself: [`crate::vino`]). This family carries the picture on the control
//! pipe; its strips are 64×16 pixels, bands interlaced, three buffers in the dock.

use crate::vino::video::haar;
use crate::vino::video_arm;
use alloc::vec::Vec;

/// Strip size: a frame is padded to multiples of it.
pub const STRIP_W: usize = 64;
pub const STRIP_H: usize = 16;

fn geometry() -> haar::Geometry {
    haar::Geometry::new(8, true, false, 0, 0x08, 3)
        .with_coding(video_arm::CodeTables::Narrow)
        .with_steady_sub_bit(0)
}

/// Width and height padded to whole strips.
pub fn padded(width: usize, height: usize) -> (usize, usize) {
    (
        width.div_ceil(STRIP_W) * STRIP_W,
        height.div_ceil(STRIP_H) * STRIP_H,
    )
}

fn joined(parts: crate::vino::kernel::KVec<crate::vino::kernel::KVec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    for p in parts.iter() {
        out.extend_from_slice(p);
    }
    out
}

/// The records of an all-black frame of the padded size (the first frame after a mode set).
pub fn black_frame(width: usize, height: usize, connector: u8) -> Option<Vec<u8>> {
    haar::black_frame_ep08(geometry(), width, height, connector)
        .ok()
        .map(joined)
}

/// The records of a frame of the padded size; `pixel(x, y)` gives red, green, blue (8 bit each).
pub fn frame(
    width: usize,
    height: usize,
    connector: u8,
    mut pixel: impl FnMut(usize, usize) -> (u8, u8, u8),
) -> Option<Vec<u8>> {
    haar::colour_frame_ep08(geometry(), width, height, connector, |x, y| {
        let (r, g, b) = pixel(x, y);
        (u16::from(r), u16::from(g), u16::from(b))
    })
    .ok()
    .map(joined)
}

/// The clear record that hands the dock the ring of its three buffers (once per mode set).
pub fn ring(connector: u8) -> [u8; 48] {
    haar::ella_stream_open(geometry(), connector)
}

/// The clear record that closes frame number `number` (from 0 after a mode set).
pub fn frame_close(connector: u8, number: u32) -> [u8; 48] {
    haar::ella_frame_close(geometry(), connector, number)
}

/// The description of the picture that the decoder configuration and the stream report start with.
pub fn mode_header(width: usize, height: usize) -> [u8; 26] {
    crate::vino::mode_header(width as u16, height as u16, 0x1800, false)
}

/// The decoder configuration (code and quantiser tables) for a picture; it is sealed with the
/// connector's picture key on its stream id.
pub fn decoder_config(header: &[u8; 26]) -> Option<Vec<u8>> {
    crate::vino::build_config(video_arm::CodeTables::Narrow, header, &[], false)
        .ok()
        .map(|v| v.0)
}

/// The stream report that restates the mode (sealed like the configuration, once after the
/// second frame).
pub fn report(header: &[u8; 26], token: &[u8; 6]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[..26].copy_from_slice(header);
    out[26..].copy_from_slice(token);
    out
}

/// The message that opens a connector's sealed picture stream (block 0 of that stream).
pub fn stream_open(token: &[u8; 10]) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[..6].copy_from_slice(&[0x04, 0x00, 0x08, 0x04, 0x01, 0x00]);
    out[6..].copy_from_slice(token);
    out
}

/// A display mode as the dock takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub hactive: u16,
    pub hblank: u16,
    pub hsync_front: u16,
    pub hsync_width: u16,
    pub vactive: u16,
    pub vblank: u16,
    pub vsync_front: u16,
    pub vsync_width: u16,
    /// Sync is active low (horizontal, vertical).
    pub negative: (bool, bool),
    pub refresh_hz: u16,
    pub clock_khz: u32,
    /// CTA video identification code, 0 without one.
    pub vic: u8,
}

impl Timing {
    /// 1920×1080 at 60 Hz (CTA mode 16), the mode every screen of that size takes.
    pub const FULL_HD: Timing = Timing {
        hactive: 1920,
        hblank: 280,
        hsync_front: 88,
        hsync_width: 44,
        vactive: 1080,
        vblank: 45,
        vsync_front: 4,
        vsync_width: 5,
        negative: (false, false),
        refresh_hz: 60,
        clock_khz: 148_500,
        vic: 16,
    };
}

/// CTA modes 1 to 59 that are 16:9 (one bit per mode); the others are 4:3.
const WIDE: u64 = 0x055_575e_beaa_ed55c;
/// Bytes of the dock's frame memory a connector gets.
const MEMORY: u32 = 48 * 1024 * 1024;

/// The set-mode message (id 0x48, sub 0x22; bytes 4..6 get the counter when it is sent).
pub fn set_mode(connector: u8, t: &Timing, token: &[u8; 6]) -> [u8; 80] {
    let mut b = [0u8; 80];
    b[0] = 0x48;
    b[2] = 0x22;
    b[22] = connector;
    b[23] = 2; // 24 bits per pixel, packed
               // the pixel clock in 10 kHz: the firmware of this family reads it here (its log names the
               // word `wPixelClock` between the buffer format and the width; seen as 0 on firmware 10.3.56
               // while only the later 32-bit field was filled)
    b[24..26].copy_from_slice(&((t.clock_khz / 10).min(0xffff) as u16).to_le_bytes());
    let flags =
        0x0400 | if t.negative.0 { 0x0100 } else { 0 } | if t.negative.1 { 0x0200 } else { 0 };
    // the picture in the dock's memory: width rounded up to 128 plus 128, as many rows as fit
    let stride = ((u32::from(t.hactive).div_ceil(128) + 1) * 128) as u16;
    let rows = (MEMORY / (u32::from(stride) * 3)).min(0xffff) as u16;
    let words = [
        t.hactive,
        t.hblank,
        t.hsync_front,
        t.hsync_width,
        t.vactive,
        t.vblank,
        t.vsync_front,
        t.vsync_width,
        flags,
        t.refresh_hz,
        stride,
        rows,
    ];
    for (i, w) in words.iter().enumerate() {
        b[26 + 2 * i..28 + 2 * i].copy_from_slice(&w.to_le_bytes());
    }
    b[58] = 0x80;
    b[60] = 0xff;
    let aspect: u16 = match t.vic {
        1..=59 if WIDE & (1 << (t.vic - 1)) != 0 => 0x2800,
        1..=59 => 0x1800,
        _ => 0x0800,
    };
    b[66..68].copy_from_slice(&(aspect | u16::from(t.vic)).to_le_bytes());
    b[68..70].copy_from_slice(&0x0200u16.to_le_bytes());
    b[70..74].copy_from_slice(&(t.clock_khz / 10).to_le_bytes());
    b[74..].copy_from_slice(token);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_full_hd_mode_set_has_the_words_measured_on_the_vendor_driver() {
        let m = set_mode(1, &Timing::FULL_HD, &[9; 6]);
        let word = |at: usize| u16::from_le_bytes([m[at], m[at + 1]]);
        assert_eq!(
            (m[0], m[2], m[22], m[23], word(24)),
            (0x48, 0x22, 1, 2, 14850)
        );
        assert_eq!(
            (word(26), word(28), word(30), word(32)),
            (1920, 280, 88, 44)
        );
        assert_eq!((word(34), word(36), word(38), word(40)), (1080, 45, 4, 5));
        assert_eq!(
            (word(42), word(44), word(46), word(48)),
            (0x0400, 60, 2048, 8192)
        );
        assert_eq!(
            (word(58), word(60), word(66), word(68), word(70)),
            (0x80, 0xff, 0x2810, 0x0200, 14850)
        );
        assert_eq!(&m[74..], &[9; 6]);
    }

    #[test]
    fn frames_are_whole_records_of_the_padded_size() {
        assert_eq!(padded(1920, 1080), (1920, 1088));
        let black = black_frame(1920, 1088, 0).expect("a black frame");
        // every record: 16 bytes of header whose size word is its length less four
        let (mut at, mut records) = (0usize, 0usize);
        while at < black.len() {
            at += usize::from(u16::from_le_bytes([black[at + 2], black[at + 3]])) + 4;
            records += 1;
        }
        assert_eq!(at, black.len());
        assert!(records > 10);
        assert!(
            black_frame(1920, 1080, 0).is_none(),
            "not a multiple of the strip height"
        );
        let bars = frame(
            128,
            32,
            1,
            |x, _| if x < 64 { (255, 0, 0) } else { (0, 0, 255) },
        )
        .expect("a frame");
        assert!(bars.len() > 64);
    }

    #[test]
    fn single_strips_make_the_same_frame_as_the_whole_picture() {
        let pixel = |x: usize, y: usize| ((x * 3) as u8, (y * 5) as u8, (x + y) as u8);
        let whole = frame(128, 32, 0, pixel).expect("a frame");
        let strips: Vec<Vec<u8>> = [(0, 0), (64, 0), (0, 16), (64, 16)]
            .iter()
            .map(|&(x, y)| strip(x, y, pixel).expect("a strip"))
            .collect();
        let refs: Vec<&[u8]> = strips.iter().map(|s| &s[..]).collect();
        assert_eq!(records(&refs, 0).expect("records"), whole);
        let part = records(&refs[1..2], 1).expect("records");
        assert!(part.len() < whole.len() && part.len() >= 16);
    }

    #[test]
    fn the_records_around_a_frame() {
        let r = ring(1);
        assert_eq!(
            (r[4], r[8], r[10], r[16], r[18], r[27]),
            (4, 1, 8, 10, 4, 2)
        );
        let c = frame_close(0, 4);
        assert_eq!((c[10], c[18], c[19], c[25], c[29]), (0x0a, 5, 1, 5, 2));
        let h = mode_header(1920, 1088);
        assert_eq!(&h[..10], &[0x18, 0, 0x0b, 3, 4, 2, 2, 0, 2, 0]);
        assert_eq!(u16::from_le_bytes([h[10], h[11]]), 1920);
        let config = decoder_config(&h).expect("a configuration");
        assert_eq!(config.len() % 2, 0);
        assert_eq!(&config[..26], &h);
        assert_eq!(stream_open(&[7; 10])[..6], [4, 0, 8, 4, 1, 0]);
    }
}

/// One encoded strip: the 64×16 pixels at (`x`, `y`) (multiples of the strip size); `pixel` is
/// asked with picture coordinates.
pub fn strip(
    x: usize,
    y: usize,
    mut pixel: impl FnMut(usize, usize) -> (u8, u8, u8),
) -> Option<Vec<u8>> {
    let mut px = |px: usize, py: usize| {
        let (r, g, b) = pixel(px, py);
        (u16::from(r), u16::from(g), u16::from(b))
    };
    let blocks = haar::colour_strip_blocks(geometry(), x, y, &mut px).ok()?;
    haar::colour_strip(geometry(), &blocks, x as u16, y as u16)
        .ok()
        .map(|v| v.0)
}

/// The records of a frame that carries only `strips` (encoded by [`strip`], in raster order:
/// rows top to bottom, left to right within a row).
pub fn records(strips: &[&[u8]], connector: u8) -> Option<Vec<u8>> {
    use crate::vino::kernel::KVec;
    let list = KVec(strips.iter().map(|s| KVec(s.to_vec())).collect());
    haar::frame_records(geometry(), &list, connector)
        .ok()
        .map(joined)
}
