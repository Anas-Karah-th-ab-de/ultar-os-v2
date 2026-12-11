//! End-to-end test crate of the browser window (tools area): `tests/keyboard.rs` runs the
//! browser's real window loop (`apps/ultar-web`, `window::run`) in a real compositor
//! (`platform/ultar-compositor`, headless) next to an input method, as the on-screen keyboard
//! is one. Apps may not depend on the compositor (tools/check-layers.toml), tools may; the
//! library itself is empty. `tests/sound.rs` builds the GStreamer sink of the TV box's full
//! engine (`system/hal/ultar-hal-wpe/gst`) and plays through it into a stand-in for the sound
//! server.
#![forbid(unsafe_code)]
