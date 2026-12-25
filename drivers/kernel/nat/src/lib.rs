//! # ultar-nat – a way to the internet for the devices behind one card
//!
//! **Area:** network, kernel part (pure logic; OFFEN-PLAN 8.1). A hotspot, or a cable the person
//! shares the internet over: the devices behind the *inside* card have addresses of their own that
//! mean nothing outside. What they send leaves with the address of the *outside* card and a port of
//! this device ([`Nat::out`]); what answers it goes back ([`Nat::back`]).
//!
//! * **Who may come in:** only the other side of a flow a device inside began, from the very address
//!   and port it was sent to (RFC 4787 "address and port-dependent filtering"). Nothing else finds its
//!   way inside, so the translation is a barrier, too.
//! * **Ports:** one endpoint inside keeps its port outside, whoever it speaks with (RFC 4787 REQ-1:
//!   calls and games that ask a server for their own address work); drawn at random from
//!   [`PORTS`], where this device draws none for itself.
//! * **Time:** as long as RFC 5382, RFC 4787 and RFC 5508 ask ([`Flow`]'s `lasts`).
//! * **Room:** [`MOST`] flows; a device that opens too many loses its own, not those of the others
//!   ([`Nat::room`]).
//!
//! Packets are changed in place and checksums by difference (RFC 1624): a damaged packet stays
//! damaged. No `unsafe`, nothing here panics on what comes from the network.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod packet;
mod table;

pub use packet::{Error, TIME_EXCEEDED};
pub use table::{Nat, MOST, PORTS};

/// An IPv4 address.
pub type V4 = [u8; 4];

#[cfg(test)]
mod tests;
