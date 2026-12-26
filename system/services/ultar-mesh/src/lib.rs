//! `ultar-mesh` – the device mesh of Ultar OS (area 4, system services).
//!
//! The person's own devices find each other in the local network, are paired once by a
//! six-digit code and then hand work over: an activity ("continue this on the other
//! device"), files and the clipboard. Every connection is end-to-end encrypted and both
//! sides prove their key; a device with an account also proves that its mesh key belongs
//! to its device key ([`binding`]). Nothing arrives unasked: the receiving device always asks its
//! person, and the sending device asks which device is meant when several can take it.
//!
//! The mesh knows devices by what they can do (screen, sound, files, apps …), so a TV or
//! a speaker joins with the same protocol and is offered only what it can take.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod acting;
pub mod activities;
mod announce;
mod apps;
pub mod arrived;
pub mod audio_link;
pub mod binding;
pub mod browse;
mod browse_service;
pub mod calls;
pub mod channel;
pub mod clip_bridge;
pub mod clip_image;
mod clip_service;
mod clip_share;
pub mod clipboard;
mod codec;
pub mod compute;
pub mod device;
pub mod file_gate;
mod greeting;
pub mod handoff;
pub mod inbox;
pub mod job_cell;
mod lending;
pub mod media_link;
mod media_service;
pub mod model;
pub mod net;
pub mod node;
pub mod offers;
pub mod own_name;
mod pairing;
mod parting;
mod person;
mod received;
mod refusal;
pub mod relay;
mod relay_line;
pub mod remote;
pub mod room;
pub mod runtime;
pub mod secure;
pub mod service;
mod service_relay;
mod switch;
pub mod transfer;
pub mod trust;
pub mod view;
mod viewbus;
pub mod voice;
pub mod ways;
pub mod wire;

pub use service::MeshService;
