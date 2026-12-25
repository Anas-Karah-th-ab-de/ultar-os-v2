//! Codes in a picture (OFFEN-PLAN 9.11, 11.13): QR codes, and the bar codes on goods –
//! EAN-13, EAN-8, UPC-A, Code 128, Code 39. Grey pixels in, text and place out; no camera, no
//! window, no files, so the camera, an app made in the workshop and a test read alike.
//!
//! A bar code is read along lines ([`line`]): level ones from the middle of the picture outwards,
//! then upright ones, each in both directions – upside down and held on its side it is the
//! same code. Patterns in a room look like bars too: a line counts only with quiet edges, a check
//! digit that fits (Code 39 has none: three lines there), and only when two lines say the same.
//!
//! The picture is hostile input: every number is bounded, nothing here panics
//! (`tests/hostile.rs`, fuzz target `codes`).

#![forbid(unsafe_code)]

mod code128;
mod code39;
mod ean;
mod line;
mod search;

/// What kind of code it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A QR code.
    Qr,
    /// The 13 digits on goods (EAN-13, also ISBN).
    Ean13,
    /// The 8 digits on small goods.
    Ean8,
    /// The 12 digits on goods from North America (an EAN-13 that begins with 0).
    UpcA,
    /// Letters and digits, on parcels and in stores.
    Code128,
    /// Capital letters and digits, in workshops and on parts.
    Code39,
}

/// A code that was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    /// Its kind.
    pub kind: Kind,
    /// What it says.
    pub text: String,
    /// Its four corners in the picture's pixels, clockwise from the first one (for a QR code its
    /// own top left; for a bar code a narrow strip around the lines read, from the picture's).
    pub corners: [(f32, f32); 4],
}

/// The first code found in the picture of `w` × `h` grey pixels, row by row: a QR code, else a
/// bar code. `None` without one, or when `gray` is not that large.
pub fn read(gray: &[u8], w: usize, h: usize) -> Option<Code> {
    if w.checked_mul(h)? != gray.len() {
        return None;
    }
    qr(gray, w, h).or_else(|| search::bars(gray, w, h))
}

/// Modules on one side of the smallest QR code.
const QR_LEAST: usize = 21;

fn qr(gray: &[u8], w: usize, h: usize) -> Option<Code> {
    if w < QR_LEAST || h < QR_LEAST {
        return None;
    }
    let grey = |x: usize, y: usize| gray.get(y * w + x).copied().unwrap_or(u8::MAX);
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, grey);
    image.detect_grids().into_iter().find_map(|grid| {
        let (_, text) = grid.decode().ok()?;
        let corners = grid.bounds.map(|p| (p.x as f32, p.y as f32));
        Some(Code {
            kind: Kind::Qr,
            text,
            corners,
        })
    })
}
