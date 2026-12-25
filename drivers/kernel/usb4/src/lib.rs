//! # ultar-usb4 - USB4 and Thunderbolt, as pure logic
//!
//! **Area:** drivers, kernel part (plan P5 in `claude/HARDWARE-REST-PLAN.md`). The Ultar kernel's
//! USB4 driver (`kernel/ultar-kern/src/drivers/usb4/`) is split in two:
//!
//! * this crate: everything that can be written without touching hardware - the control packets
//!   routers and the connection manager exchange ([`ctl`], with [`crc`]), the router, adapter and
//!   path configuration spaces ([`regs`]), the host interface rings ([`nhi`]), the control channel
//!   on top of them ([`chan`]) and the software connection manager ([`cm`]): enumerate routers,
//!   react to hot plug, build USB3, PCIe and DisplayPort tunnels ([`tunnel`]) out of paths
//!   ([`path`]);
//! * the kernel module: PCI binding of the host interface, DMA memory for the rings, polling, the
//!   console command `usb4` and `/proc/ultar/usb4`.
//!
//! Hardware: Intel's integrated USB4 host routers (Meteor Lake / Arrow Lake-H "Gen14", host
//! interfaces 8086:7ec2 and 8086:7ec3 of the Beelink GTi15 Ultra, router device id 0x7eb2) and any
//! USB4 device router (docks, hubs, monitors). The adapter layout of the Beelink host router was
//! read on server3 under Ubuntu (30.11.2026): lane adapters 1-4 (two USB4 ports), DP IN 5 and 6,
//! host interface 7, PCIe down 8 and 9, USB3 down 12 and 13.
//!
//! Sources: the USB4 specification (configuration spaces, control packets, host interface) and
//! register read-outs of the real router; the Linux driver served only as a description. No code
//! was copied.
//!
//! Everything is `no_std` with `alloc`, without `unsafe`, and tested on the host against a
//! simulated fabric ([`sim`], tests only).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

extern crate alloc;

pub mod chan;
pub mod cm;
mod cm_events;
pub mod consent;
pub mod crc;
pub mod ctl;
mod ctl_codec;
pub mod drom;
pub mod error;
pub mod hopid;
pub mod ident;
mod leftover;
pub mod nhi;
pub mod ops;
pub mod path;
pub mod regs;
pub mod report;
pub mod route;
pub mod router;
pub mod tunnel;

#[cfg(test)]
pub mod sim;

#[cfg(test)]
mod tests;

pub use error::Error;
pub use route::Route;
