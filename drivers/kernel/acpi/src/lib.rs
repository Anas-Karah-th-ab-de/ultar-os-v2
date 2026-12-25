//! # ultar-acpi - what the firmware's tables say, without running their code
//!
//! **Area:** drivers, kernel part (OFFEN-PLAN 3.20). ACPI tables are data; two of their kinds (DSDT, SSDT) hold
//! AML, byte code the firmware's maker wrote for an interpreter in the kernel. This kernel has none, on purpose: the
//! code would run in ring 0 with access to every port and all memory. But the *declarations* in it can be read like any
//! other structure – which devices there are, their ids and addresses –, and that is what [`aml`] does. What a method
//! would compute (whether a device is present, its resources, a battery's charge) stays unknown and is said to be so.
//!
//! * [`table`]: header, length, checksum of a table;
//! * [`hest`]: whether the firmware wants PCIe errors first;
//! * [`aml`]: the devices described in DSDT and SSDT.
//!
//! Every length and offset in a table is checked against the table; nothing here can read past it, recurse without
//! end or collect without a limit (host tests, random and shortened tables).
//!
//! Source: ACPI Specification 6.5 (public), chapters 5 (tables), 6 (device objects), 18 (error reporting), 20 (AML).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod aml;
pub mod hest;
pub mod table;
