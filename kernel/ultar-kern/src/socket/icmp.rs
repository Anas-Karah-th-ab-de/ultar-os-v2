//! ICMP-Echo-Sockets für `ping` (Linux-ABI). Zwei Arten, beide nur für Echo:
//!
//! * `socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)` – der „Ping-Socket“ von Linux, für jeden
//!   Benutzer (wie Ubuntu mit `net.ipv4.ping_group_range = 0 2147483647`): der Kern setzt die
//!   Kennung (den Port des Sockets) und die Prüfsumme, das Programm bekommt die ICMP-Nachricht
//!   ohne IP-Kopf (`iputils-ping`).
//! * `socket(AF_INET, SOCK_RAW, IPPROTO_ICMP)` – nur für root (wie Linux mit `CAP_NET_RAW`): die
//!   Kennung wählt das Programm, es bekommt das ganze IP-Paket (`busybox ping`).
//!
//! Anders als ein Roh-Socket unter Linux senden beide nur Echo-Anfragen (Typ 8, Code 0) und
//! bekommen nur die Echo-Antworten der Ziele und Kennungen, an die sie selbst gesendet haben:
//! kein gefälschtes ICMP (Umleitung, Unerreichbar), kein Mitlesen fremden Verkehrs. Ziele prüft
//! dieselbe Sperre wie bei UDP (`NetView::may_reach`: Namensraum, „nur Internet“; Brandmauer: `sperre ziel`).

use super::{device, flush, give_port, key, poll, send_over, src_over, Sock, MAX_DGRAM, MAX_RX, SOCKS};
use crate::isolation::net::NetView;
use crate::net::csum;
use alloc::vec::Vec;
use ultar_firewall::Ip;

/// Art eines ICMP-Sockets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icmp {
    /// Kein ICMP-Socket (UDP oder TCP).
    No,
    /// Ping-Socket: Kennung vom Kern, Empfang ohne IP-Kopf.
    Dgram,
    /// Roh-Socket (root): Kennung vom Programm, Empfang mit IP-Kopf.
    Raw,
    /// Kein ICMP: EAPOL-Rahmen einer Netzkarte (`socket/eapol.rs`), sobald der Socket an sie
    /// gebunden ist.
    Eapol(Option<usize>),
}

/// Neuer ICMP-Socket. `Err`: negative Fehlernummer (EPERM für einen Roh-Socket ohne root,
/// ENFILE bei voller Tabelle).
pub fn create(raw: bool, v6: bool) -> Result<usize, i64> {
    if raw && crate::cred::current().euid() != 0 {
        return Err(-1); // EPERM: Roh-Sockets nur für root, wie Linux ohne CAP_NET_RAW
    }
    let id = super::create(true, v6).ok_or(-23)?;
    if let Some(s) = SOCKS.lock().get_mut(&id) {
        s.icmp = if raw { Icmp::Raw } else { Icmp::Dgram };
    }
    Ok(id)
}

/// Die Echo-Anfrage, die `s` an `to` (oder sein verbundenes Ziel) sendet: geprüft, mit Kennung
/// (Ping-Socket) und Prüfsumme; das Ziel und die Kennung werden gemerkt, ihre Antworten dürfen herein.
fn echo_request(s: &mut Sock, data: &[u8], to: Option<Ip>, view: NetView) -> Result<(Ip, Vec<u8>), i64> {
    let ip = to.unwrap_or(s.rip);
    if ip.is_any() && to.is_none() {
        return Err(-89); // EDESTADDRREQ
    }
    if data.len() > MAX_DGRAM {
        return Err(-90); // EMSGSIZE
    }
    // nur Echo-Anfragen mit vollständigem Kopf (Linux `ping_v4_sendmsg` verlangt dasselbe;
    // ICMPv6: Typ 128)
    if data.len() < 8 || data[0] != if ip.is_v6() { 128 } else { 8 } || data[1] != 0 {
        return Err(-22); // EINVAL
    }
    let ip = ip.or_loopback();
    s.takes(ip)?;
    view.may_reach(ip, 0, &device())?;
    if !crate::firewall::ausgehend_erlaubt(crate::firewall::ICMP, ip, 0) {
        return Err(-super::EPERM);
    }
    if !crate::vpn::allows(crate::firewall::ICMP, ip, 0, 0) || !s.has_way(ip, 0) {
        return Err(-super::ENETUNREACH);
    }
    let mut m = Vec::new();
    if crate::heap::fallible(|| m.try_reserve_exact(data.len())).is_err() {
        return Err(-105); // ENOBUFS
    }
    m.extend_from_slice(data);
    if s.icmp == Icmp::Dgram {
        m[4..6].copy_from_slice(&s.lport.to_be_bytes());
    }
    m[2] = 0;
    m[3] = 0;
    // (die Prüfsumme von ICMPv6 rechnet die Adressen mit: `ip6::packet`)
    let c = csum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    let peer = (ip, u16::from_be_bytes([m[4], m[5]]));
    if !s.peers.contains(&peer) {
        if s.peers.len() >= 16 {
            s.peers.remove(0);
        }
        s.peers.push(peer);
    }
    Ok((ip, m))
}

/// `send`/`sendto` auf einem ICMP-Socket: Anzahl der Bytes oder negative Fehlernummer.
pub fn send(id: usize, data: &[u8], to: Option<Ip>) -> i64 {
    let caller = NetView::current();
    let mut ss = SOCKS.lock();
    give_port(&mut ss, id);
    let Some(s) = ss.get_mut(&id) else { return -9 };
    let view = s.view(caller);
    let (ip, m) = match echo_request(s, data, to, view) {
        Ok(d) => d,
        Err(e) => return e,
    };
    let sender = (s.ns, s.cards());
    drop(ss);
    send_over(sender, src_over(ip, sender.1), ip, if ip.is_v6() { ultar_ip6::ICMP6 } else { 1 }, &m);
    flush();
    poll();
    data.len() as i64
}

/// Eine eingetroffene Echo-Antwort (`body`: ICMP-Nachricht, `packet`: das IP-Paket) für die
/// ICMP-Sockets, die an `src` mit ihrer Kennung gesendet haben; `ns`: Namensraum des Rahmens.
pub fn reply_in(ns: u64, src: Ip, packet: &[u8], body: &[u8]) {
    // a damaged reply is dropped here, as Linux does before any socket sees it
    if !src.is_v6() && csum(body) != 0 {
        return;
    }
    let ident = u16::from_be_bytes([body[4], body[5]]);
    let mut ss = SOCKS.lock();
    for (&id, s) in ss.iter_mut() {
        if !matches!(s.icmp, Icmp::Dgram | Icmp::Raw) || !s.peers.contains(&(src, ident)) || !s.sees(ns, src) {
            continue;
        }
        let msg = if s.icmp == Icmp::Raw { packet } else { body };
        // wie UDP: begrenzt in Zahl und Bytes, dem Besitzer angerechnet; ohne Speicher fällt die Antwort weg
        let waiting: usize = s.dgrams.iter().map(|d| d.2.len()).sum();
        if s.dgrams.len() >= 64 || waiting + msg.len() > MAX_RX {
            continue;
        }
        let owner = s.owner;
        let dgrams = &mut s.dgrams;
        let stored = crate::heap::scope(owner, || match crate::mem::try_copy(msg) {
            Some(d) if crate::heap::fallible(|| dgrams.try_reserve(1)).is_ok() => {
                dgrams.push_back((src, 0, d));
                true
            }
            _ => false,
        });
        if stored {
            key(id).changed(crate::kernspeed::Src::Udp);
        }
    }
}
