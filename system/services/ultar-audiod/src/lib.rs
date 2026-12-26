//! `ultar-audiod` – the audio service of Ultar OS (area 4, system services).
//!
//! Drives the playback controls of the sound cards through the HAL
//! ([`ultar_hal_linux::CardControls`]): volume and mute of the output in use, the
//! choice of output, `audio.state` (retained). The chosen output and each card's volume
//! and mute are kept in a checked state file and restored at start (the kernel starts
//! every card at its driver default). Cards that come and go (USB) are noticed within
//! [`service::TICK`]. Without a sound card the state says `present: false` and every
//! change answers `NoDevice`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod aec;
pub mod align;
pub mod capture;
pub mod cards;
pub mod conn;
pub mod device;
mod devices;
mod ends;
pub mod engine;
pub mod inputs;
pub mod mic_apps;
pub mod mix;
pub mod mixer;
pub mod nodecards;
pub mod resample;
pub mod routes;
pub mod service;
pub mod sound;
pub mod streams;

pub use mixer::Mixer;
pub use service::AudioService;
