//! `ultar-camstream` – the one way to the camera's pictures (UI plan §3.3, S23).
//!
//! The kernel's camera node belongs to the camera service `ultar-camerad` alone: it decides
//! who gets pictures (the person's choice, the kernel's word about the peer) and reports who
//! watches (`sensor.camera`, the green mark). Everybody else – the camera app, a video call,
//! an Android app – reads the pictures from its stream socket with this crate.
//!
//! | Part | Module |
//! |---|---|
//! | The stream protocol (hello, answer, pictures, end) | [`proto`] |
//! | A reader that keeps the newest picture, on a thread of its own | [`client`] |
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod client;
pub mod proto;
