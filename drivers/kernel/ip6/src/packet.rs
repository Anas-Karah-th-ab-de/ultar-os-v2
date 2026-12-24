//! The IPv6 header, its extension headers, and the checksum of ICMPv6.

use crate::addr::{Ip, V6};
use crate::{HEADER, ICMP6};
use alloc::vec::Vec;

/// What is needed of a received packet's headers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Head {
    /// sender
    pub src: V6,
    /// destination
    pub dst: V6,
    /// hop limit
    pub hops: u8,
    /// protocol of the body (TCP, UDP, ICMPv6)
    pub proto: u8,
    /// where the body starts
    pub body: usize,
    /// where the packet ends (never behind the received bytes)
    pub end: usize,
}

/// Most extension headers looked at in one packet.
const MAX_EXTENSIONS: usize = 8;

/// Reads the headers of `p`. `None`: drop it – not IPv6, shorter than it says, a **fragment**
/// (nothing here puts them together, as for IPv4), a routing header with segments left (RFC 5095),
/// or an unknown extension header.
pub fn parse(p: &[u8]) -> Option<Head> {
    let h: &[u8; HEADER] = p.first_chunk()?;
    if h[0] >> 4 != 6 {
        return None;
    }
    let end = HEADER + usize::from(u16::from_be_bytes([h[4], h[5]]));
    let p = p.get(..end)?;
    let (mut proto, mut at) = (h[6], HEADER);
    for i in 0..=MAX_EXTENSIONS {
        let step = |p: &[u8]| Some((*p.get(at)?, (usize::from(*p.get(at + 1)?) + 1) * 8));
        let (next, len) = match proto {
            // hop-by-hop options stand only right after the header
            0 if i == 0 => step(p)?,
            60 => step(p)?,
            43 if *p.get(at + 3)? == 0 => step(p)?,
            6 | 17 | ICMP6 => {
                return Some(Head {
                    src: first16(&h[8..])?,
                    dst: first16(&h[24..])?,
                    hops: h[7],
                    proto,
                    body: at,
                    end,
                })
            }
            _ => return None,
        };
        proto = next;
        at += len;
        p.get(..at)?;
    }
    None
}

pub(crate) fn first16(b: &[u8]) -> Option<V6> {
    b.first_chunk().copied()
}

/// A packet from `src` to `dst` (addresses as on the wire).
pub fn build(src: V6, dst: V6, proto: u8, hops: u8, body: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(HEADER + body.len());
    p.extend_from_slice(&[0x60, 0, 0, 0]);
    p.extend_from_slice(&(body.len().min(65535) as u16).to_be_bytes());
    p.extend_from_slice(&[proto, hops]);
    p.extend_from_slice(&src);
    p.extend_from_slice(&dst);
    p.extend_from_slice(body);
    p
}

/// The one's complement sum of the pseudo header (RFC 8200 §8.1) and `body`: 0xffff over a body with
/// its right checksum in it.
pub fn sum(src: V6, dst: V6, proto: u8, body: &[u8]) -> u16 {
    let words = |b: &[u8]| {
        b.chunks(2)
            .map(|w| u64::from(u16::from_be_bytes([w[0], w.get(1).copied().unwrap_or(0)])))
            .sum::<u64>()
    };
    let mut s = words(&src) + words(&dst) + body.len() as u64 + u64::from(proto) + words(body);
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    s as u16
}

/// Writes the checksum of the ICMPv6 message `m` into it.
pub fn seal(src: V6, dst: V6, m: &mut [u8]) {
    if m.len() >= 4 {
        m[2..4].copy_from_slice(&[0, 0]);
        let c = !sum(src, dst, ICMP6, m);
        m[2..4].copy_from_slice(&c.to_be_bytes());
    }
}

/// A datagram with its checksum in a packet; `ports`: from, to.
pub fn udp(src: V6, dst: V6, hops: u8, ports: (u16, u16), data: &[u8]) -> Vec<u8> {
    let mut u = Vec::with_capacity(8 + data.len());
    for w in [ports.0, ports.1, (8 + data.len()) as u16, 0] {
        u.extend_from_slice(&w.to_be_bytes());
    }
    u.extend_from_slice(data);
    // 0 stands for "none", which IPv6 does not allow (RFC 8200 §8.1)
    let c = match !sum(src, dst, 17, &u) {
        0 => 0xffff,
        c => c,
    };
    u[6..8].copy_from_slice(&c.to_be_bytes());
    build(src, dst, 17, hops, &u)
}

/// "Packet too big" (ICMPv6 type 2) or "fragmentation needed" (ICMP type 3, code 4): the MTU of the way and what the packet it is about was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooBig {
    /// MTU the router told
    pub mtu: u32,
    /// sender of the packet that did not fit (this device)
    pub src: Ip,
    /// its destination
    pub dst: Ip,
    /// its TCP ports
    pub ports: (u16, u16),
    /// its TCP sequence number
    pub seq: u32,
}

/// Reads a "packet too big" message about a TCP segment. Who gets it must still compare ports and
/// sequence number with a connection: any host can send this message.
pub fn too_big(m: &[u8]) -> Option<TooBig> {
    if m.first() != Some(&2) || m.get(1) != Some(&0) {
        return None;
    }
    let p = m.get(8..)?;
    let h: &[u8; HEADER + 8] = p.first_chunk()?;
    if h[0] >> 4 != 6 || h[6] != 6 {
        return None;
    }
    Some(TooBig {
        mtu: u32::from_be_bytes([m[4], m[5], m[6], m[7]]),
        src: Ip::V6(first16(&h[8..])?),
        dst: Ip::V6(first16(&h[24..])?),
        ports: (u16::from_be_bytes([h[40], h[41]]), u16::from_be_bytes([h[42], h[43]])),
        seq: u32::from_be_bytes([h[44], h[45], h[46], h[47]]),
    })
}

/// The same message of IPv4 (RFC 1191), about a TCP segment. An old router names no MTU (0). The
/// checksum is the caller's to check.
pub fn fragmentation_needed(m: &[u8]) -> Option<TooBig> {
    let h: &[u8; 28] = m.first_chunk()?;
    let p = &m[8..];
    let tcp: &[u8; 8] = p.get(usize::from(p[0] & 0xf) * 4..)?.first_chunk()?;
    // the first piece of the packet only: the others carry no ports
    let first = u16::from_be_bytes([p[6], p[7]]) & 0x1fff == 0;
    if h[..2] != [3, 4] || p[0] >> 4 != 4 || p[0] & 0xf < 5 || p[9] != 6 || !first {
        return None;
    }
    let ip = |at: usize| Ip::V4([p[at], p[at + 1], p[at + 2], p[at + 3]]);
    Some(TooBig {
        mtu: u32::from(u16::from_be_bytes([h[6], h[7]])),
        src: ip(12),
        dst: ip(16),
        ports: (u16::from_be_bytes([tcp[0], tcp[1]]), u16::from_be_bytes([tcp[2], tcp[3]])),
        seq: u32::from_be_bytes([tcp[4], tcp[5], tcp[6], tcp[7]]),
    })
}
