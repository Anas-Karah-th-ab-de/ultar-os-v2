//! # ultar-pcie - what the kernel decides about PCI Express, without hardware
//!
//! **Area:** drivers, kernel part (OFFEN-PLAN 3.20, 4.10, 7.18). The firmware numbers the buses and places
//! the registers of everything that is there at the start; what comes later (a disk in a hot-plug slot, a
//! dock behind a Thunderbolt port) the kernel has to set up itself, and what fails on the way it has to
//! notice. The rules are here, as functions over a configuration space ([`Cfg`]) that the tests simulate:
//!
//! * [`cap`]: the PCI Express capability of a function - port type, link, slot, payload size;
//! * [`slot`]: a hot-plug slot from „something is there“ to „bring it up“ and from the button to
//!   „take it out“, with the waiting times in between;
//! * [`fenster`]: the address windows of a bridge and how the registers of the devices behind it are
//!   placed in them;
//! * [`baum`]: finding everything behind a port, numbering its buses, placing it and writing it down;
//! * [`aer`]: PCIe errors (Advanced Error Reporting) - what a port reports, how bad it is, what to do.
//!
//! Source: PCI Express Base Specification (public overview and the register layouts as used by the open
//! drivers of the BSDs), PCI-to-PCI Bridge Architecture Specification 1.2. No code from Linux (GPL).
//!
//! Nothing a device says is believed without a bound: a device in a slot can be hostile (Thunderbolt), so
//! sizes, bus numbers and the depth of the tree are limited by what the port above it was given.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod aer;
pub mod baum;
pub mod cap;
pub mod fenster;
pub mod slot;

#[cfg(test)]
mod sim;

/// Address of a function on segment 0.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Bdf {
    /// Bus.
    pub bus: u8,
    /// Device (0..=31).
    pub dev: u8,
    /// Function (0..=7).
    pub func: u8,
}

impl Bdf {
    /// `bus:dev.func`.
    pub const fn new(bus: u8, dev: u8, func: u8) -> Bdf {
        Bdf { bus, dev, func }
    }

    /// From a requester id (`bus << 8 | dev << 3 | func`).
    pub const fn of_id(id: u16) -> Bdf {
        Bdf { bus: (id >> 8) as u8, dev: (id >> 3 & 0x1f) as u8, func: (id & 7) as u8 }
    }

    /// As a requester id.
    pub const fn id(self) -> u16 {
        (self.bus as u16) << 8 | (self.dev as u16 & 0x1f) << 3 | self.func as u16 & 7
    }
}

/// The configuration space of segment 0 (the kernel: ports 0xCF8/0xCFC and the memory window; the tests: a
/// simulated tree). Offsets are multiples of 4; a function that is not there reads all ones.
pub trait Cfg {
    /// Reads the word at `off`.
    fn read(&mut self, at: Bdf, off: u16) -> u32;
    /// Writes the word at `off`.
    fn write(&mut self, at: Bdf, off: u16, v: u32);
    /// Writes one half of a word (`off` even): the control or the status half of a register, the other stays untouched.
    fn write16(&mut self, at: Bdf, off: u16, v: u16);
    /// Waits.
    fn wait_ms(&mut self, ms: u32);

    /// Changes the bits `mask` of the word at `off` to those of `v`. Not for registers whose other half is
    /// cleared by writing ones (status words): those callers write zeros there.
    fn change(&mut self, at: Bdf, off: u16, mask: u32, v: u32) {
        let old = self.read(at, off);
        self.write(at, off, old & !mask | v & mask);
    }
}
