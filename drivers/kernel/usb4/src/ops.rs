//! Router operations: a command the router carries out on request (opcode in router CS 26,
//! metadata in CS 25, data in CS 9-24). The manager sets "operation valid"; the router clears it
//! when done and leaves a status.

use crate::chan::Cfg;
use crate::ctl::Space;
use crate::error::{Error, Result};
use crate::regs::router;
use crate::route::Route;

/// Longest a router operation may take.
pub const OP_TIMEOUT_US: u64 = 500_000;

/// Runs operation `opcode` with `metadata` on the router at `route`; returns the metadata the
/// router left.
pub fn run(c: &mut impl Cfg, route: Route, opcode: u16, metadata: u32) -> Result<u32> {
    c.write(route, Space::Router, 0, router::CS_25, &[metadata])?;
    c.write(
        route,
        Space::Router,
        0,
        router::CS_26,
        &[opcode as u32 | router::CS_26_OV],
    )?;
    let end = c.now_us() + OP_TIMEOUT_US;
    loop {
        let v = c.read1(route, Space::Router, 0, router::CS_26)?;
        if v & router::CS_26_OV == 0 {
            if v & router::CS_26_ONS != 0 {
                return Err(Error::Operation(0xff));
            }
            let status = ((v >> 24) & 0x3f) as u8;
            if status != 0 {
                return Err(Error::Operation(status));
            }
            return c.read1(route, Space::Router, 0, router::CS_25);
        }
        if c.now_us() >= end {
            return Err(Error::Timeout);
        }
        c.delay_us(1000);
    }
}

/// The first `n` dwords of data an operation left ([`run`] came back without an error).
pub fn data(c: &mut impl Cfg, route: Route, n: usize) -> Result<alloc::vec::Vec<u32>> {
    c.read(route, Space::Router, 0, router::CS_9, n.min(16))
}
