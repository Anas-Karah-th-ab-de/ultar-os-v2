//! `ultar-tv` – the TV shell of Ultar OS for older TV boxes (RK3128 class: 32-bit ARM, about
//! 1 GB of memory, a remote control instead of a mouse): one full-screen home screen of large
//! tiles, operated with the D-pad, OK, back and home keys; every app runs full screen without
//! a title bar (the compositor's phone mode), and the home key of the remote always comes back
//! here (the compositor hands it to the shell, no app can keep it).
//!
//! - [`model`]: the tiles and the focus on their grid (pure, tested).
//! - [`view`]: the widget tree of the home screen.
//! - [`pairing`]: pairing with the person's phone or computer by a QR code (the device mesh).
//! - [`program`]: the connection to the compositor and the bus, the loop.
//!
//! See `docs/integration/tv-box-rk3128.md`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod i18n;
pub mod model;
pub mod pairing;
pub mod program;
pub mod status;
pub mod view;
