//! Recording: the camera's pictures as they come, in an AVI file ("Motion JPEG"). The writer is
//! [`ultar_mjpeg::avi`] – shared with the media player's tests, so that what the player is
//! tested with is what the camera writes. Sound is not recorded yet.

pub use ultar_mjpeg::avi::{movi_start, Recorder, MAX_BYTES};
