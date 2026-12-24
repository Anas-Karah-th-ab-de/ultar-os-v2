//! Frames of the type EAPOL (0x888E) on a cable: the only link-layer frames a program can see or
//! send (OFFEN-PLAN 8.5).
//!
//! `socket(AF_PACKET, SOCK_RAW, htons(0x888E))`, then `bind` to one interface, as on Linux: a
//! network that asks for a sign-in (802.1X) speaks this before there is an address, and the switch
//! lets nothing else through until then. For the network service alone: it takes the right
//! `NET_ADMIN`, only the first network namespace, and every other type is refused
//! (`EPROTONOSUPPORT`) – no program reads or forges the traffic of others this way.
//!
//! Received: the whole frame with its Ethernet header. Sent: the same; the sender's address is
//! always the card's own.

use super::{flush, key, mac_of, poll, raw_send, Icmp, SOCKS};
use crate::isolation::net::{self as netns, NetView};
use crate::isolation::rights::Rights;

pub const AF_PACKET: u64 = 17;
pub const ETHERTYPE: u16 = 0x888e;
const HEADER: usize = 14;
/// Largest frame sent (an Ethernet frame).
const MAX_FRAME: usize = 1514;
/// Frames waiting in one socket.
const MAX_WAITING: usize = 32;

/// `socket(AF_PACKET, typ, proto)`; `proto` as in the call: in network byte order.
pub fn create(typ: u64, proto: u64) -> Result<usize, i64> {
    if typ & 0xf != 3 || (proto as u16).swap_bytes() != ETHERTYPE {
        return Err(-93); // EPROTONOSUPPORT
    }
    let may = crate::syscall::with(|p| p.g.iso.rights.has(Rights::NET_ADMIN)).unwrap_or(false);
    if !may || NetView::current().ns != netns::HOST {
        return Err(-1);
    }
    let id = super::create(true, false).ok_or(-23)?;
    if let Some(s) = SOCKS.lock().get_mut(&id) {
        s.icmp = Icmp::Eapol(None);
    }
    Ok(id)
}

/// `bind` with a `sockaddr_ll` (`addr`): to the interface it names. `None`: not a socket of this
/// kind.
pub fn bind(id: usize, addr: &[u8]) -> Option<i64> {
    let mut ss = SOCKS.lock();
    let s = ss.get_mut(&id).filter(|s| matches!(s.icmp, Icmp::Eapol(_)))?;
    let Some(a) = crate::le::arr::<8>(addr, 0).filter(|a| u64::from(u16::from_le_bytes([a[0], a[1]])) == AF_PACKET) else {
        return Some(-22);
    };
    let nic = (i32::from_le_bytes([a[4], a[5], a[6], a[7]]) - FIRST_INDEX) as usize;
    if mac_of(nic).is_none() {
        return Some(-19); // ENODEV
    }
    s.icmp = Icmp::Eapol(Some(nic));
    s.dgrams.clear();
    Some(0)
}

/// Interface numbers as `/sys/class/net/<if>/ifindex` and rtnetlink give them: 1 is the loopback.
const FIRST_INDEX: i32 = 2;

/// Sends the frame `data` over the interface socket `id` is bound to.
pub fn send(id: usize, data: &[u8]) -> i64 {
    let nic = match SOCKS.lock().get(&id).map(|s| s.icmp) {
        Some(Icmp::Eapol(Some(nic))) => nic,
        Some(_) => return -107, // ENOTCONN
        None => return -9,
    };
    let typed = data.get(12..HEADER) == Some(&ETHERTYPE.to_be_bytes()[..]);
    if !typed || data.len() > MAX_FRAME {
        return -22;
    }
    let Some(mac) = mac_of(nic) else { return -19 };
    let mut f = data.to_vec();
    f[6..12].copy_from_slice(&mac);
    // (a cable takes no frame below 60 bytes)
    f.resize(f.len().max(60), 0);
    if !raw_send(nic, &f) {
        return -105; // ENOBUFS
    }
    flush();
    poll();
    data.len() as i64
}

/// The frame `f` came in on `nic`: to the sockets bound to it.
pub fn input(nic: usize, f: &[u8]) {
    let mut ss = SOCKS.lock();
    for (&id, s) in ss.iter_mut().filter(|(_, s)| s.icmp == Icmp::Eapol(Some(nic))) {
        if s.dgrams.len() >= MAX_WAITING {
            continue;
        }
        let (owner, dgrams) = (s.owner, &mut s.dgrams);
        let stored = crate::heap::scope(owner, || {
            let copy = crate::mem::try_copy(f).filter(|_| crate::heap::fallible(|| dgrams.try_reserve(1)).is_ok());
            copy.map(|d| dgrams.push_back((super::Ip::ANY4, 0, d))).is_some()
        });
        if stored {
            key(id).changed(crate::kernspeed::Src::Udp);
        }
    }
}
