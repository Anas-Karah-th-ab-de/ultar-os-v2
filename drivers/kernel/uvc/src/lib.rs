//! # ultar-uvc - USB cameras (USB Video Class 1.1/1.5), as far as calls and photos need them
//!
//! **Area:** drivers, kernel part (OFFEN-PLAN 4.19). Used by the kernel's xHCI driver (`gen_xhci/uvc.rs`) and by the
//! driver process `ultar-usbtreiber`; the transfers are theirs, the rules are here:
//!
//! * [`layout`]: what the descriptors say – format, picture sizes, settings – and what is chosen of it;
//! * [`frames`]: pictures put together from the payloads of an isochronous or a bulk endpoint;
//! * [`raw`]: uncompressed pictures: how they are handed on, and their colours for a JPEG encoder.
//!
//! A camera with MJPEG gives that. One without – many built into cheap laptops, most capture sticks – gives YUY2 or
//! NV12; such a picture is handed on with a head of 16 octets ([`raw::HEAD`]) that no JPEG can start with, and the camera
//! service makes a JPEG of it.
//!
//! Everything here is the word of a foreign device: every length is checked, nothing grows beyond [`frames::JPEG_MAX`] and
//! [`raw::MOST`].
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod frames;
pub mod layout;
pub mod raw;

pub use frames::{Frames, Payload};
pub use layout::*;

/// Largest picture there is, with its head: what a reader has to have room for.
pub const PICTURE_MAX: usize = if frames::JPEG_MAX > raw::MOST {
    frames::JPEG_MAX
} else {
    raw::MOST
};

/// Whether `picture` is one a reader can use: a JPEG by its start, or an uncompressed one that is whole.
pub fn usable(picture: &[u8]) -> bool {
    raw::read(picture).is_some()
        || picture.len() > 4
            && picture.len() <= frames::JPEG_MAX
            && picture.starts_with(&[0xFF, 0xD8])
}

#[cfg(test)]
mod tests;
