//! Messages of neighbour discovery (RFC 4861) and multicast listener reports (RFC 3810).
//!
//! They come from anybody on the link, so [`parse`] takes a message only when it passes **every**
//! check of RFC 4861 §6.1 and §7.1: hop limit 255 (nobody behind a router can send it), code 0, right
//! checksum, no option of length zero.

use crate::addr::{self, V6};
use crate::packet::{self, first16, Head};
use crate::ICMP6;
use alloc::vec::Vec;

/// Most prefixes and name servers taken from one advertisement.
const MAX_LIST: usize = 8;

/// A prefix in a router advertisement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Prefix {
    /// the prefix, bits behind `len` cleared
    pub prefix: V6,
    /// its length
    pub len: u8,
    /// addresses in it are on this link
    pub on_link: bool,
    /// an address may be formed from it
    pub auto: bool,
    /// seconds an address of it is valid
    pub valid: u32,
    /// seconds it should be used for new connections
    pub preferred: u32,
}

/// A router advertisement.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Advert {
    /// hop limit to use (0: not said)
    pub hops: u8,
    /// seconds it is a way out (0: it is none)
    pub lifetime: u16,
    /// preference (RFC 4191): 1 high, 0 medium, -1 low
    pub preference: i8,
    /// addresses are given by DHCPv6 (`dhcp6`)
    pub managed: bool,
    /// DHCPv6 has other things to say: name servers
    pub other: bool,
    /// Ethernet address of the router
    pub mac: Option<[u8; 6]>,
    /// MTU of the link
    pub mtu: Option<u32>,
    /// prefixes
    pub prefixes: Vec<Prefix>,
    /// name servers with their lifetime in seconds
    pub dns: Vec<(V6, u32)>,
}

/// A message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Message {
    /// type 135: who has `target`?
    Solicit {
        /// address asked for
        target: V6,
        /// Ethernet address of who asks
        mac: Option<[u8; 6]>,
    },
    /// type 136: `target` is at `mac`
    Neighbour {
        /// the address
        target: V6,
        /// where it is
        mac: Option<[u8; 6]>,
        /// an answer to a question
        solicited: bool,
        /// replaces what was known
        replace: bool,
    },
    /// type 134
    Router(Advert),
}

/// The options of a message, `None` if one of them is malformed.
fn options(mut b: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut v = Vec::new();
    while !b.is_empty() {
        let len = usize::from(*b.get(1)?) * 8;
        if len == 0 {
            return None;
        }
        v.push((b[0], b.get(..len)?));
        b = &b[len..];
    }
    Some(v)
}

fn mac_of(o: &[(u8, &[u8])], kind: u8) -> Option<[u8; 6]> {
    let m: [u8; 6] = *o.iter().find(|o| o.0 == kind && o.1.len() == 8)?.1[2..].first_chunk()?;
    // never a group address: every packet for the neighbour would go to many
    (m[0] & 1 == 0).then_some(m)
}

/// Reads the ICMPv6 message `m` of a packet with head `h`. `None`: not one of these, or not valid.
pub fn parse(h: &Head, m: &[u8]) -> Option<Message> {
    let kind = *m.first()?;
    if !(134..=136).contains(&kind) || h.proto != ICMP6 || h.hops != 255 || *m.get(1)? != 0 {
        return None;
    }
    if packet::sum(h.src, h.dst, ICMP6, m) != 0xffff {
        return None;
    }
    if kind == 134 {
        return advert(h, m).map(Message::Router);
    }
    let target = first16(m.get(8..24)?)?;
    let opts = options(&m[24..])?;
    if addr::is_multicast(target) || target == addr::ANY || target == addr::LOOPBACK {
        return None;
    }
    if kind == 135 {
        let mac = mac_of(&opts, 1);
        // a question without a sender is the search for a duplicate: to the group, without an address
        let search = h.src == addr::ANY;
        if search && (h.dst != addr::solicited_node(target) || mac.is_some()) {
            return None;
        }
        return Some(Message::Solicit { target, mac });
    }
    let solicited = m[4] & 0x40 != 0;
    if solicited && addr::is_multicast(h.dst) || h.src == addr::ANY {
        return None;
    }
    Some(Message::Neighbour {
        target,
        mac: mac_of(&opts, 2),
        solicited,
        replace: m[4] & 0x20 != 0,
    })
}

fn advert(h: &Head, m: &[u8]) -> Option<Advert> {
    if !addr::is_link_local(h.src) {
        return None;
    }
    let f: &[u8; 16] = m.first_chunk()?;
    let opts = options(&m[16..])?;
    let be = |b: &[u8], at: usize| Some(u32::from_be_bytes(*b.get(at..)?.first_chunk()?));
    let mut a = Advert {
        hops: f[4],
        lifetime: u16::from_be_bytes([f[6], f[7]]),
        // the reserved value 2 counts as medium
        preference: match f[5] >> 3 & 3 {
            1 => 1,
            3 => -1,
            _ => 0,
        },
        managed: f[5] & 0x80 != 0,
        other: f[5] & 0x40 != 0,
        mac: mac_of(&opts, 1),
        ..Advert::default()
    };
    for (kind, o) in opts {
        match kind {
            3 if o.len() == 32 && o[2] <= 128 && a.prefixes.len() < MAX_LIST => {
                a.prefixes.push(Prefix {
                    prefix: addr::masked(first16(&o[16..])?, o[2]),
                    len: o[2],
                    on_link: o[3] & 0x80 != 0,
                    auto: o[3] & 0x40 != 0,
                    valid: be(o, 4)?,
                    preferred: be(o, 8)?,
                });
            }
            5 if o.len() == 8 => a.mtu = be(o, 4),
            25 if o.len() >= 24 => {
                let life = be(o, 4)?;
                let room = MAX_LIST - a.dns.len();
                let list = o[8..].chunks_exact(16).filter_map(first16);
                a.dns.extend(list.take(room).map(|d| (d, life)));
            }
            _ => {}
        }
    }
    Some(a)
}

fn icmp(src: V6, dst: V6, mut m: Vec<u8>) -> Vec<u8> {
    packet::seal(src, dst, &mut m);
    packet::build(src, dst, ICMP6, 255, &m)
}

fn message(kind: u8, flags: u8, target: V6, option: Option<(u8, [u8; 6])>) -> Vec<u8> {
    let mut m = Vec::with_capacity(32);
    m.extend_from_slice(&[kind, 0, 0, 0, flags, 0, 0, 0]);
    m.extend_from_slice(&target);
    if let Some((o, mac)) = option {
        m.extend_from_slice(&[o, 1]);
        m.extend_from_slice(&mac);
    }
    m
}

/// "Who has `target`?" from `src` (`::`: the search for a duplicate) to `dst`.
pub fn solicit(src: V6, dst: V6, target: V6, mac: [u8; 6]) -> Vec<u8> {
    let own = (src != addr::ANY).then_some((1, mac));
    icmp(src, dst, message(135, 0, target, own))
}

/// "`target` is here, at `mac`" to `dst`; to everybody it is no answer to a question.
pub fn neighbour(target: V6, dst: V6, mac: [u8; 6]) -> Vec<u8> {
    let flags = if addr::is_multicast(dst) { 0x20 } else { 0x60 };
    icmp(target, dst, message(136, flags, target, Some((2, mac))))
}

/// "Is there a router?" from `src`.
pub fn router_solicit(src: V6, mac: [u8; 6]) -> Vec<u8> {
    let mut m = Vec::from([133u8, 0, 0, 0, 0, 0, 0, 0]);
    if src != addr::ANY {
        m.extend_from_slice(&[1, 1]);
        m.extend_from_slice(&mac);
    }
    icmp(src, addr::ALL_ROUTERS, m)
}

/// The report "I listen to `groups`" (MLDv2, RFC 3810 §5.2): switches that watch for it (snooping)
/// pass a group's packets on only to who reported it. With the hop-by-hop option "router alert".
pub fn listener_report(src: V6, groups: &[V6]) -> Vec<u8> {
    let mut m = Vec::from([143u8, 0, 0, 0, 0, 0, 0, groups.len().min(255) as u8]);
    for g in groups.iter().take(255) {
        // "changed to exclude nobody": join
        m.extend_from_slice(&[4, 0, 0, 0]);
        m.extend_from_slice(g);
    }
    packet::seal(src, addr::MLD_ROUTERS, &mut m);
    let mut body = Vec::from([ICMP6, 0, 5, 2, 0, 0, 1, 0]);
    body.extend_from_slice(&m);
    packet::build(src, addr::MLD_ROUTERS, 0, 1, &body)
}
