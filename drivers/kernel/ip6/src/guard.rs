//! What the barrier of a cell lets through over IPv6 (the IPv4 side is `isolation/net.rs` of the
//! kernel). Only what is known to be the internet passes; everything else is closed.
//!
//! At home every device usually has a **public** IPv6 address, so "private range or not" says
//! nothing: the network the device itself is in counts as local, with the /48 around it – a home or an
//! office gets a /56 or a /48 and splits it, and a neighbour's network in the same /48 is no
//! loss.

use crate::addr::{self, V6};

/// Where a destination is, seen from this device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// A public address outside this network.
    Internet,
    /// The local network: link-local, private (`fc00::/7`), or the network of an own address.
    Lan,
    /// Never for a cell: this device, multicast, tunnels into IPv4, reserved ranges.
    Closed,
}

/// Where `dst` is; `own`: this device's IPv6 addresses.
pub fn place(dst: V6, own: &[V6]) -> Place {
    if dst == addr::ANY || dst == addr::LOOPBACK || addr::is_multicast(dst) || own.contains(&dst) {
        return Place::Closed;
    }
    if addr::is_link_local(dst) || addr::is_ula(dst) {
        return Place::Lan;
    }
    // NAT64 leads anywhere in IPv4: decided by the caller with the rules for IPv4 (`embedded_v4`)
    let nat64 = dst[..12] == [0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0];
    // 2000::/3 without 6to4 (2002::/16) and Teredo (2001::/32): both are tunnels to an IPv4 address
    let public = dst[0] & 0xe0 == 0x20 && dst[..2] != [0x20, 2] && dst[..4] != [0x20, 1, 0, 0];
    let near = own.iter().any(|o| global(*o) && addr::same_prefix(*o, dst, 48));
    match (near, nat64 || public) {
        (true, _) => Place::Lan,
        (false, true) => Place::Internet,
        (false, false) => Place::Closed,
    }
}

/// Whether an own address says which network is around this device.
fn global(a: V6) -> bool {
    !addr::is_link_local(a) && !addr::is_ula(a) && a != addr::LOOPBACK
}
