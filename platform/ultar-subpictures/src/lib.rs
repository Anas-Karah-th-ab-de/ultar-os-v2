//! Subtitles that lie in a film as pictures: a Blu-ray's (PGS, [`pgs`]) and a DVD's (VobSub,
//! [`vobsub`], with the packets of its `.sub` file, [`packet`], and the text of its `.idx`,
//! [`idx`]). Bytes in, a picture of one line out ([`Drawn`]); which bytes belong to a line and
//! when it is shown is the player's business (`ultar_playback::pictures`).
//!
//! The bytes are hostile input: every size is looked at before anything is drawn, no more than
//! [`MAX_PIXELS`] are, a run never writes past its picture, and what makes no sense shows nothing
//! (fuzz target `subpictures`).

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
pub mod idx;
pub mod packet;
pub mod pgs;
pub mod vobsub;

/// Longest side of a film's picture and of a line's.
pub const MAX_SIDE: u32 = 4096;
/// Most pixels drawn for one line.
pub const MAX_PIXELS: usize = 4 << 20;

/// The number of two bytes at `at`.
pub(crate) fn be16(b: &[u8], at: usize) -> Option<u16> {
    let two = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([two[0], two[1]]))
}

/// One picture of a line and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// Its first column and row on the film's picture.
    pub x: u32,
    pub y: u32,
    /// Its size.
    pub width: u32,
    pub height: u32,
    /// Blue, green, red and how opaque, for each pixel.
    pub bgra: Vec<u8>,
}

impl Patch {
    /// The part of the picture that leaves out `[across, down]` and is `[wide, high]`; empty when
    /// it lies beside the picture.
    fn part(self, [across, down, wide, high]: [u32; 4]) -> Patch {
        let width = wide.min(self.width.saturating_sub(across));
        // (a part without a width has no rows either: its first would begin behind the last)
        let rows = if width == 0 { 0 } else { self.height };
        let height = high.min(rows.saturating_sub(down));
        let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
        for row in down..down + height {
            let from = (row as usize * self.width as usize + across as usize) * 4;
            bgra.extend_from_slice(&self.bgra[from..from + width as usize * 4]);
        }
        Patch {
            width,
            height,
            bgra,
            ..self
        }
    }
}

/// What is shown at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// The size of the film's picture the places count on (often not that of the film as it was
    /// packed later).
    pub canvas: (u32, u32),
    /// The pictures, the later ones above.
    pub patches: Vec<Patch>,
}
