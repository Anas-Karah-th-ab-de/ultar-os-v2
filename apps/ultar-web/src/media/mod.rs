//! Sound and video of web pages, played by the browser itself (no browser engine needed).
//! The player is the system's (`ultar-playback`, shared with the media app): the file is
//! fetched, its sound decoded in pure Rust and played through the sound server, its pictures
//! decoded from MP4/H.264; both follow one clock. Only [`relay`] is the browser's own: the
//! sound socket of its cell. Not supported yet: WebM video (VP8/VP9/AV1), Opus sound, streams
//! (HLS/DASH) and sites that build their player with scripts.

pub mod relay;

pub use ultar_playback::{audio, clock, player, sink, video, Picture, RATE};
