//! # ultar-web – the Ultar Browser
//!
//! **Area:** apps (area 7, plan §3.0). The browser process: tabs, address field with search,
//! history, downloads, site permissions, tracking protection and the browser window, drawn
//! with `ultar-ui` and shown through the compositor (`ultar-surface`). Web pages are rendered by
//! an engine behind [`engine::WebEngine`]:
//!
//! * [`engine::remote::RemoteEngine`] – the engine host `ultar-web-engine` of the engine bundle
//!   (the Servo host `external/servo-host` on the PC, the WPE WebKit host `external/wpe-host` on the
//!   TV box), a separate process that runs in its own cell ([`cell`]) **without network** (a private
//!   loopback; the one way out is the browser's Tor socket) and without the user's files except the
//!   downloads folder; frames come through shared memory.
//! * [`engine::reader`] – the reader engine when the host is missing or refuses, and
//!   [`engine::offline`] when no page can be loaded at all.
//! * [`engine::test_engine::TestEngine`] – a deterministic in-process engine for headless
//!   tests (pages are solid colours, history, downloads and permission requests are scripted).
//!
//! The browser process itself holds no engine code and no C library: it is a static Rust
//! program. Design: `docs/archiv/integration/ultar-web.md`.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

pub mod app;
pub mod catalog;
pub mod cell;
pub mod chrome;
pub mod engine;
pub mod filter;
pub mod ipc;
#[cfg(all(feature = "tor", feature = "bus"))]
pub mod lookup;
pub mod media;
pub mod model;
pub mod privacy;
pub mod url;
pub mod window;
