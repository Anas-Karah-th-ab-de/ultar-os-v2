//! End-to-end test crate of the browser window (tools area): `tests/keyboard.rs` runs the
//! browser's real window loop (`apps/ultar-web`, `window::run`) in a real compositor
//! (`platform/ultar-compositor`, headless) next to an input method, as the on-screen keyboard
//! is one. Apps may not depend on the compositor (tools/check-layers.toml), tools may; the
//! library itself is empty.
#![forbid(unsafe_code)]
