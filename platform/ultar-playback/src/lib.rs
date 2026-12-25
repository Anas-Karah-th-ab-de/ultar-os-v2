//! Sound and video files, played without a browser engine: the sound is decoded in pure Rust
//! ([`audio`]: MP3, AAC, FLAC, Vorbis, Opus, WAV) and played through the sound server ([`sink`]:
//! a media stream of `ultar-audiod`), the pictures are decoded from H.264 in MP4 or Matroska or
//! from AVI/Motion JPEG, as the camera records ([`video`]); both follow one clock ([`clock`]).
//! [`player::Player`] runs this on threads and hands the newest picture and its state to its
//! window.
//!
//! Two users: the browser (a page's `<audio>`/`<video>`, fetched into memory) and the media
//! app (a file of a place, read from the disk as it plays: [`source::Source::File`]).
//!
//! Subtitles come as text ([`text`], [`mkv::subtitle_tracks`]) or, from Blu-ray and DVD, as
//! pictures ([`pictures`]).
//!
//! Not supported yet: the pictures of VP8/VP9/AV1 and H.265 (they are named), sound of an AVI
//! file other than 16-bit PCM, streams (HLS/DASH).

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod audio;
mod avi;
mod avi_sound;
pub mod clock;
mod ebml;
mod effort;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
pub mod gain;
mod h264;
#[cfg(test)]
mod hostile_tests;
mod look;
pub mod mkv;
pub mod pictures;
pub mod player;
mod shape;
pub mod sink;
pub mod source;
pub mod text;
pub mod video;

pub use effort::Effort;

/// Sound of the sound card: 48 kHz, stereo, 16 bit.
pub const RATE: u32 = 48_000;

/// A picture of the video, ready for the canvas (`0xXXRRGGBB` little-endian rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Width and height as they are to be shown: a DVD's film is wider than its pixels.
    pub shape: (u32, u32),
    /// The pixels, `width * height * 4` bytes (blue, green, red, unused).
    pub xrgb: Vec<u8>,
}
