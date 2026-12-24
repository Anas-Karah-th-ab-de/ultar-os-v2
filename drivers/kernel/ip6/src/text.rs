//! Addresses as text (RFC 5952 written, RFC 4291 §2.2 read) and the state of an interface as lines.

use crate::addr::{self, Ip, V6};
use crate::iface::{Iface, Origin};
use alloc::format;
use alloc::string::String;
use core::fmt::{Display, Formatter, Result};

/// An IPv6 address as text; its zone is left out.
struct Text(V6);

impl Display for Text {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let a = addr::unzoned(self.0);
        let mut w = [0u16; 8];
        for (w, b) in w.iter_mut().zip(a.chunks(2)) {
            *w = u16::from_be_bytes([b[0], b[1]]);
        }
        // the longest run of zeros, at least two words, the first of equal ones
        let (mut at, mut len) = (8, 1);
        for i in 0..8 {
            let n = w[i..].iter().take_while(|w| **w == 0).count();
            if n > len {
                (at, len) = (i, n);
            }
        }
        let mut i = 0;
        while i < 8 {
            if i == at {
                f.write_str("::")?;
                i += len;
                continue;
            }
            if i > 0 && i != at + len {
                f.write_str(":")?;
            }
            write!(f, "{:x}", w[i])?;
            i += 1;
        }
        Ok(())
    }
}

impl Display for Ip {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Ip::V4([a, b, c, d]) => write!(f, "{a}.{b}.{c}.{d}"),
            Ip::V6(a) => Text(*a).fmt(f),
        }
    }
}

/// An IPv4 address: four numbers up to 255 without a sign or leading blanks.
pub fn parse_v4(s: &str) -> Option<[u8; 4]> {
    let mut o = [0u8; 4];
    let mut parts = s.split('.');
    for b in &mut o {
        let t = parts.next()?;
        if t.is_empty() || t.len() > 3 || !t.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *b = t.parse().ok()?;
    }
    parts.next().is_none().then_some(o)
}

/// An IPv6 address, also with an IPv4 address at its end; no zone.
pub fn parse_v6(s: &str) -> Option<V6> {
    let (head, tail) = match s.split_once("::") {
        Some((h, t)) => (h, Some(t)),
        None => (s, None),
    };
    let mut a = [0u8; 16];
    let h = words(head, tail.is_none(), &mut a)?;
    let Some(tail) = tail else { return (h == 16).then_some(a) };
    let mut b = [0u8; 16];
    let t = words(tail, true, &mut b)?;
    if h + t > 14 {
        return None;
    }
    a[16 - t..].copy_from_slice(&b[..t]);
    Some(a)
}

/// The words of `s` into `out`; how many bytes. `last`: an IPv4 address may stand at the end.
fn words(s: &str, last: bool, out: &mut V6) -> Option<usize> {
    if s.is_empty() {
        return Some(0);
    }
    let mut n = 0;
    let mut parts = s.split(':').peekable();
    while let Some(p) = parts.next() {
        if last && parts.peek().is_none() && p.contains('.') {
            out.get_mut(n..n + 4)?.copy_from_slice(&parse_v4(p)?);
            return Some(n + 4);
        }
        if p.is_empty() || p.len() > 4 || !p.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let w = u16::from_str_radix(p, 16).ok()?;
        out.get_mut(n..n + 2)?.copy_from_slice(&w.to_be_bytes());
        n += 2;
    }
    Some(n)
}

impl Ip {
    /// Reads an address of either family.
    pub fn parse(s: &str) -> Option<Ip> {
        parse_v4(s).map(Ip::V4).or_else(|| parse_v6(s).map(Ip::V6))
    }
}

impl Iface {
    /// The state as `key=value` lines (`/sys/class/net/<if>/ultar_ipv6`).
    pub fn text(&self, now: u64) -> String {
        let mut t = format!("state={}\n", if self.on { "on" } else { "off" });
        if !self.on {
            return t;
        }
        t += &format!("mtu={}\nneighbours={}\n", self.mtu(), self.neighbours.len());
        t += &format!("managed={}\nduplicates={}\n", u8::from(self.managed), self.conflicts);
        let mode = match (self.fixed(), self.tunnel()) {
            (None, None) => "auto",
            (_, None) => "static",
            _ => "tunnel",
        };
        t += &format!("mode={mode}\ndhcp={}\n", self.dhcp.word());
        for a in &self.addresses {
            let state = match (a.usable(), a.deprecated(now)) {
                (false, _) if a.double() => "duplicate",
                (false, _) => "tentative",
                (true, true) => "deprecated",
                (true, false) => "preferred",
            };
            let origin = match a.origin {
                Origin::Auto => "auto",
                Origin::Dhcp => "dhcp",
                Origin::Fixed => "static",
            };
            t += &format!("address={}/{} {state} {origin}\n", Ip::V6(a.ip), a.len);
        }
        for r in self.routers(now) {
            t += &format!("gateway={}\n", Ip::V6(r));
        }
        for (p, len) in self.prefixes() {
            t += &format!("prefix={}/{len}\n", Ip::V6(p));
        }
        for d in self.dns() {
            t += &format!("dns={}\n", Ip::V6(d));
        }
        t
    }
}
