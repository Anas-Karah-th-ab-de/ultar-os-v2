//! The device's name service (OFFEN-PLAN 8.2b, N5): `127.0.0.53`, port 53 – the network service asks the
//! name server of the right network for each question (`ultar-netd`, `names.rs`).
//!
//! It is the one place on the host's loopback that a cell reaches as well, if it has a way out at all
//! (the barrier, `isolation/net.rs`): its question goes into the host's namespace, and only the answer
//! of this address and port comes back to the socket that asked. A namespace without a way out has
//! nobody at this address of its own loopback.
//!
//! **Who asks** stands in the sender's address, `127.128.0.0/9` with the user id in its low bits: made
//! by the kernel, so the service can hold an app to its networks for names, too. Only a process with
//! the right `NET_ADMIN` can be the service.

use super::Sock;
use crate::isolation::net as netns;
use ultar_firewall::Ip;

/// Its address.
pub const SERVICE: [u8; 4] = [127, 0, 0, 53];
const PORT: u16 = 53;
/// User ids that fit into the sender's address.
const USERS: u32 = 1 << 23;

/// Whether `ip`:`port` is the name service.
pub fn is(ip: Ip, port: u16) -> bool {
    ip == Ip::V4(SERVICE) && port == PORT
}

/// The sender address of a question of user `uid` (`127.0.0.1`: the id does not fit).
pub fn sender(uid: u32) -> Ip {
    let [_, b, c, d] = uid.to_be_bytes();
    Ip::V4(if uid < USERS { [127, 0x80 | b, c, d] } else { [127, 0, 0, 1] })
}

impl Sock {
    /// The namespace packets to `ip`:`port` are sent in: the socket's own, for the name service the
    /// host's.
    pub(super) fn ns_to(&self, ip: Ip, port: u16) -> u64 {
        if self.guard.on() && is(ip, port) {
            netns::HOST
        } else {
            self.ns
        }
    }

    /// Whether this socket asked the name service what `src`:`sp` answers to `dst`.
    pub(super) fn asked(&self, src: Ip, sp: u16, dst: Ip) -> bool {
        is(src, sp) && self.peers.contains(&(src, sp)) && dst == sender(self.app)
    }
}
