//! The document scanner: the sheet is found in the camera's picture ([`detect`]), cut out and
//! straightened ([`warp`]) and cleaned for reading and printing ([`enhance`]).

pub mod detect;
pub mod enhance;
pub mod warp;

pub use detect::{detect, Quad};
pub use enhance::{enhance, Tone};
pub use warp::{warp, Plane};

use crate::frame::Frame;

/// One page from a camera picture: the sheet found in it (the whole picture when none is found),
/// straightened and cleaned.
pub fn page(frame: &Frame, quad: Option<Quad>, tone: Tone) -> Frame {
    let quad = quad.unwrap_or_else(|| Quad::whole(frame.w, frame.h));
    let flat = warp(frame, &quad).unwrap_or_else(|| frame.clone());
    enhance(&flat, tone)
}
