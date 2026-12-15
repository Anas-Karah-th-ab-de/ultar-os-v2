//! # ultar-hal-wpe – WPE WebKit behind a safe interface
//!
//! **Area:** system HAL (area 3). Used only by the engine host of the Ultar Browser on devices
//! whose graphics chip cannot run Servo's renderer (`external/wpe-host`, the TV box RK3128,
//! `docs/integration/tv-box-rk3128.md`).
//!
//! WebKit's API is GObject C. A small C layer (`shim/`) holds everything that touches it and
//! never calls back into Rust: what happened is read as plain [`Event`]s. This crate holds that
//! layer and every `unsafe` call into it (`src/ffi.rs`); what it hands out is safe:
//!
//! * [`Wpe`] is the started engine – one per process, bound to the thread that started it
//!   (neither `Send` nor `Sync`).
//! * A rendered picture ([`Frame`]) lies in memory the page process can still write. It is
//!   therefore only ever **copied out** row by row, never borrowed, and it keeps the engine
//!   borrowed so that no call can release it meanwhile.
//! * Pictures are painted by the CPU into shared memory; WebKit renders the next picture of a
//!   tab only after [`Wpe::tab_frame_done`].
//!
//! Without the feature `wpe` the crate holds only the event type and builds everywhere (the
//! WebKit runtime exists only for the device, built by `tools/ultar-web-br`).
//!
//! Beside the crate, not part of it: `gst/ultaraudiosink.c`, the GStreamer plug-in through
//! which WebKit's page processes play their sound to the Ultar sound server. It is built on
//! its own against the runtime's GStreamer (`.github/workflows/tvbox-web-host.yml`) and
//! tested in `tools/web-e2e/tests/sound.rs`.

#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

#[cfg(test)]
mod abi_tests;
mod event;
#[cfg(feature = "wpe")]
#[allow(unsafe_code)]
mod ffi;

pub use event::{kind, Event};
#[cfg(feature = "wpe")]
pub use ffi::{Config, Frame, Key, Pointer, Wpe};

/// The kernel's memory report (`MemTotal: … kB` and so on), from which the engine host derives
/// the memory limit of a page process; `None` where the kernel offers none.
pub fn meminfo() -> Option<String> {
    std::fs::read_to_string("/proc/meminfo").ok()
}
