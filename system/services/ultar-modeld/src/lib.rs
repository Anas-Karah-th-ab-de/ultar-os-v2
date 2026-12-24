//! `ultar-modeld` – the model packs of the helper on the system bus (area 4, system services;
//! ADR `docs/archiv/architecture/adr-modellpakete.md`, OFFEN-PLAN 5.14a).
//!
//! It looks for signed packs on the drives (`/media/<drive>/ultar-models/`), says how each fits
//! the device (memory, graphics unit, free space) and installs one into `/data/ultar/models`
//! after an administrator confirmed it in the system dialog. Every part and every whole file is
//! checked against the signed manifest (`ultar-modelpack`); an interrupted installation goes on
//! where it stopped. It is the only one that writes the model folder; the model service
//! (`ultar-llm`) reads it and takes the new model at its next load.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod choice;
pub mod device;
pub mod job;
pub mod packs;
pub mod service;

pub use service::ModelD;
