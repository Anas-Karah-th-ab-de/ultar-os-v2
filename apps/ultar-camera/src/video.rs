//! Recording: the camera's pictures as they come, in an AVI file ("Motion JPEG"). The writer is
//! [`ultar_mjpeg::avi`] – shared with the media player's tests, so that what the player is
//! tested with is what the camera writes. With the person's yes for the microphone the sound goes
//! in as a second stream ([`crate::mic`]).

pub use ultar_mjpeg::avi::{movi_start, movi_start_with_sound, Recorder, Sound, MAX_BYTES};
