//! IPv4 packets as a router reads and changes them: addresses, ports, the time to live, the segment
//! size in a SYN, and the messages it sends when a packet cannot go on.

use crate::V4;
use alloc::vec::Vec;
use ultar_tcp::checksum;

pub(crate) const ICMP: u8 = 1;
pub(crate) const TCP: u8 = 6;
pub(crate) const UDP: u8 = 17;
/// Header of an IPv4 packet without options.
const HEAD: usize = 20;
/// Most of the packet a message quotes, headers included (RFC 1812 §4.3.2.3: 576 in all).
const QUOTE: usize = 576 - HEAD - 8;
/// ICMP: "time to live exceeded in transit".
pub const TIME_EXCEEDED: (u8, u8) = (11, 0);

/// Why a packet does not go on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// It went through too many routers: the sender is told ([`message`] with [`TIME_EXCEEDED`]).
    Old,
    /// No protocol that can be translated, or a header that does not fit.
    Odd,
    /// The table has no room for another flow of this device.
    Full,
}

fn be16(p: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*p.get(at..)?.first_chunk::<2>()?))
}

fn put(p: &mut [u8], at: usize, bytes: &[u8]) {
    if let Some(place) = p.get_mut(at..at + bytes.len()) {
        place.copy_from_slice(bytes);
    }
}

fn address(p: &[u8], at: usize) -> Option<V4> {
    p.get(at..)?.first_chunk().copied()
}

/// The checksum `old` after the bytes `was` became `is` (RFC 1624, equation 3); even lengths.
fn changed(old: u16, was: &[u8], is: &[u8]) -> u16 {
    let sum = |b: &[u8], flip: u16| {
        b.chunks_exact(2).fold(0u32, |s, w| s + u32::from(u16::from_be_bytes([w[0], w[1]]) ^ flip))
    };
    let mut s = u32::from(!old) + sum(was, 0xffff) + sum(is, 0);
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    !(s as u16)
}

/// Which end of a packet is meant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum End {
    Source,
    Target,
}

/// Where the parts of a packet are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parts {
    pub proto: u8,
    /// Length of the IP header.
    pub body: usize,
    pub source: (V4, u16),
    pub target: (V4, u16),
    /// The first bytes of the body are a whole transport header.
    pub whole: bool,
}

impl Parts {
    /// Reads a packet with a transport this crate translates. Of an echo message the number stands
    /// for both ports. `quoted`: the beginning of a packet inside a message, eight bytes of its
    /// body are enough.
    pub fn read(p: &[u8], quoted: bool) -> Option<Parts> {
        let first = *p.first()?;
        let body = usize::from(first & 15) * 4;
        // (a piece of a packet has no ports; the kernel drops those before)
        if first >> 4 != 4 || body < HEAD || be16(p, 6)? & 0x3fff != 0 || p.len() < body + 8 {
            return None;
        }
        let proto = *p.get(9)?;
        let ends = |a, b| Some(((address(p, 12)?, a), (address(p, 16)?, b)));
        let (source, target) = match proto {
            TCP | UDP => ends(be16(p, body)?, be16(p, body + 2)?)?,
            ICMP if matches!(p.get(body)?, 0 | 8) => {
                let number = be16(p, body + 4)?;
                ends(number, number)?
            }
            _ => return None,
        };
        let whole = proto != TCP || p.len() >= body + 20;
        (whole || quoted).then_some(Parts {
            proto,
            body,
            source,
            target,
            whole,
        })
    }

    /// Address and port (of an echo its number) of `end` become `to`; all checksums follow.
    pub fn change(&self, p: &mut [u8], end: End, to: (V4, u16)) {
        let (port_at, was) = match end {
            End::Source => (self.body, self.source),
            End::Target => (self.body + 2, self.target),
        };
        readdress(p, end, to.0);
        let (port_at, sum_at, pseudo) = match self.proto {
            TCP => (port_at, self.body + 16, true),
            UDP => (port_at, self.body + 6, true),
            // the number of an echo; its checksum does not cover the addresses
            _ => (self.body + 4, self.body + 2, false),
        };
        put(p, port_at, &to.1.to_be_bytes());
        // (a quoted TCP header ends before its checksum; UDP without one stays so)
        let Some(old) = be16(p, sum_at).filter(|s| self.whole && (self.proto != UDP || *s != 0)) else {
            return;
        };
        let mut new = changed(old, &was.1.to_be_bytes(), &to.1.to_be_bytes());
        if pseudo {
            new = changed(new, &was.0, &to.0);
        }
        if self.proto == UDP && new == 0 {
            new = 0xffff;
        }
        put(p, sum_at, &new.to_be_bytes());
    }

    /// The flags of a TCP segment.
    pub fn flags(&self, p: &[u8]) -> u8 {
        p.get(self.body + 13).copied().filter(|_| self.proto == TCP).unwrap_or(0)
    }
}

/// The address of `end` in the IP header becomes `to`; the sum of the header follows.
pub(crate) fn readdress(p: &mut [u8], end: End, to: V4) {
    let at = if end == End::Source { 12 } else { 16 };
    if let (Some(was), Some(sum)) = (address(p, at), be16(p, 10)) {
        put(p, 10, &changed(sum, &was, &to).to_be_bytes());
        put(p, at, &to);
    }
}

/// One router more: `false` when the packet must not go on.
pub(crate) fn age(p: &mut [u8]) -> bool {
    let (Some(&ttl), Some(&proto), Some(sum)) = (p.get(8), p.get(9), be16(p, 10)) else {
        return false;
    };
    if ttl <= 1 {
        return false;
    }
    put(p, 10, &changed(sum, &[ttl, proto], &[ttl - 1, proto]).to_be_bytes());
    put(p, 8, &[ttl - 1]);
    true
}

/// The segment size a SYN offers is at most `most`: the other side is told what fits through here.
pub(crate) fn clamp(p: &mut [u8], parts: &Parts, most: u16) {
    const SYN: u8 = 2;
    let end = parts.body + usize::from(p.get(parts.body + 12).map_or(0, |b| b >> 4)) * 4;
    let mut at = parts.body + 20;
    if parts.flags(p) & SYN == 0 {
        return;
    }
    while at + 1 < end.min(p.len()) {
        match (p[at], p[at + 1]) {
            (0, _) => return,
            (1, _) => at += 1,
            (2, 4) => {
                let (Some(had), Some(sum)) = (be16(p, at + 2), be16(p, parts.body + 16)) else {
                    return;
                };
                if had > most {
                    // (the option may begin at an odd byte: the words of the sum are the segment's)
                    let from = (at + 2) & !1;
                    let to = (at + 5) & !1;
                    let was = p.get(from..to).map(Vec::from).unwrap_or_default();
                    put(p, at + 2, &most.to_be_bytes());
                    let is = p.get(from..to).unwrap_or_default();
                    let new = changed(sum, &was, is);
                    put(p, parts.body + 16, &new.to_be_bytes());
                }
                return;
            }
            (_, len) if len >= 2 => at += usize::from(len),
            _ => return,
        }
    }
}

/// Reads a message about a packet (ICMP "unreachable", "time exceeded", "parameter problem"):
/// where the packet it quotes begins.
pub(crate) fn quoted(p: &[u8]) -> Option<(usize, Parts)> {
    let body = usize::from(*p.first()? & 15) * 4;
    let is = *p.get(9)? == ICMP && matches!(p.get(body)?, 3 | 11 | 12);
    // (a message that arrived damaged is not repeated with a right sum)
    if !is || body < HEAD || checksum::of(p.get(body..)?) != 0 {
        return None;
    }
    let at = body + 8;
    Some((at, Parts::read(p.get(at..)?, true)?))
}

/// After the packet inside a message changed: its sum anew.
pub(crate) fn sum_message(p: &mut [u8]) {
    let body = usize::from(p.first().map_or(5, |b| b & 15)) * 4;
    put(p, body + 2, &[0, 0]);
    let sum = checksum::of(p.get(body..).unwrap_or_default());
    put(p, body + 2, &sum.to_be_bytes());
}

/// The message `(type, code)` about packet `p` from the router's address `from` to its sender; `mtu`
/// goes into "fragmentation needed". `None`: about this packet none may be sent (RFC 1122 §3.2.2).
pub fn message(p: &[u8], from: V4, what: (u8, u8), mtu: u16) -> Option<Vec<u8>> {
    let (source, target) = (address(p, 12)?, address(p, 16)?);
    let body = usize::from(*p.first()? & 15) * 4;
    let about_message = *p.get(9)? == ICMP && !matches!(p.get(body)?, 0 | 8);
    let nobody = |a: V4| a[0] == 0 || a[0] == 127 || a[0] >= 224;
    if about_message || nobody(source) || nobody(target) {
        return None;
    }
    let quote = p.get(..p.len().min(QUOTE))?;
    let len = u16::try_from(HEAD + 8 + quote.len()).ok()?;
    let mut m = Vec::with_capacity(usize::from(len));
    m.extend([0x45, 0]);
    m.extend(len.to_be_bytes());
    m.extend([0, 0, 0, 0, 64, ICMP, 0, 0]);
    m.extend(from);
    m.extend(source);
    let sum = checksum::of(&m);
    put(&mut m, 10, &sum.to_be_bytes());
    m.extend([what.0, what.1, 0, 0, 0, 0]);
    m.extend(mtu.to_be_bytes());
    m.extend(quote);
    sum_message(&mut m);
    Some(m)
}
