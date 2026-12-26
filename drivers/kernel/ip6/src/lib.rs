//! # ultar-ip6 - IPv6 of the Ultar kernel as pure logic
//!
//! **Area:** network, kernel part (pure logic). The kernel (`kernel/ultar-kern/src/ip6.rs`) hands in
//! frames, the time and random numbers and sends what comes out; everything that decides is here
//! and is tested on the host.
//!
//! * [`Ip`]: an address of either family. The socket layer of the kernel knows only this type, so a
//!   rule that has no answer for IPv6 does not compile instead of letting it through.
//! * [`packet`]: the IPv6 header and its extension headers, ICMPv6 with its checksum.
//! * [`nd`]: messages of neighbour discovery (RFC 4861), read with every check the RFC demands.
//! * [`iface`]: the state of one interface: addresses with duplicate detection (RFC 4862), random
//!   interface identifiers that change every day (RFC 8981), routers, prefixes, name servers
//!   (RFC 8106) and the neighbour table ([`neigh`], which the kernel uses for ARP too); or the fixed
//!   address a person set.
//! * [`dhcp6`]: the DHCPv6 client (RFC 8415), where the router says there is a server.
//! * [`guard`]: what the "internet only" barrier of a cell lets through.
//!
//! Not here, on purpose: redirects (ignored: any neighbour could send them), fragments (dropped as
//! for IPv4), routing headers with work left to do (RFC 5095).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

extern crate alloc;

pub mod addr;
pub mod dhcp6;
pub mod guard;
pub mod iface;
pub mod nd;
pub mod neigh;
pub mod packet;
mod text;

pub use addr::Ip;
pub use text::{parse_v4, parse_v6};

/// Ethernet type of IPv6.
pub const ETHERTYPE: u16 = 0x86dd;
/// Protocol number of ICMPv6.
pub const ICMP6: u8 = 58;
/// Smallest MTU every IPv6 link has (RFC 8200 §5).
pub const MIN_MTU: u32 = 1280;
/// Length of the IPv6 header.
pub const HEADER: usize = 40;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
