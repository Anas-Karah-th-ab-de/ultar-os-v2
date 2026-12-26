//! ARP der Netzkarten: Antwort auf Anfragen nach der eigenen Adresse, Lernen (nur was uns betrifft)
//! und Zähler je Schnittstelle für `/sys/class/net/<if>/ultar_ipv4` – damit am Gerät sichtbar ist,
//! ob eine Gegenstelle nach unserer Adresse fragt und ob die Antwort die Karte erreicht (OFFEN-PLAN 4.3l).

use super::{mac_of, raw_send};
use crate::net::eth;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_ip6::neigh::{Look, Pace, Table};

/// Which Ethernet address an address in the network of a card has. Until 26.12.2026 what was learned once counted until the
/// next start, for all cards alike: in another network whose router has the same address – two boxes of one make – everything
/// went to the router of the network before, and nothing came back.
static NEIGHBOURS: Mutex<Table<(usize, [u8; 4])>> = Mutex::new(Table::new(Pace { ask: 300, tries: 10, gone: 300 }));

/// The Ethernet address of `hop` for a packet that leaves now through interface `nic` (`my`, `from`); `None`: it is asked for.
pub(super) fn of(nic: usize, my: [u8; 6], from: [u8; 4], hop: [u8; 4], now: u64) -> Option<[u8; 6]> {
    let look = NEIGHBOURS.lock().look((nic, hop), now);
    if matches!(look, Look::Send { ask: true, .. } | Look::Wait { ask: true }) {
        let mut a = vec![0, 1, 8, 0, 6, 4, 0, 1];
        a.extend_from_slice(&my);
        a.extend_from_slice(&from);
        a.extend_from_slice(&[0; 6]);
        a.extend_from_slice(&hop);
        raw_send(nic, &eth([0xff; 6], my, 0x0806, &a));
    }
    match look {
        Look::Send { mac, .. } => Some(mac),
        Look::Wait { .. } | Look::Gone => None,
    }
}

/// The Ethernet address `ip` had in the network of interface `n`.
pub fn known(n: usize, ip: [u8; 4]) -> Option<[u8; 6]> {
    NEIGHBOURS.lock().mac((n, ip))
}

/// Interface `n` may be in another network now (cable back in, a new address): who was there is asked for again.
pub fn moved(n: usize) {
    NEIGHBOURS.lock().retain(|a| a.0 != n);
}

/// What the ARP of one interface saw and did.
#[derive(Clone, Copy, Default)]
struct Stats {
    /// requests for the interface's own address
    for_me: u64,
    /// requests for other addresses (another host, or an address this interface does not have)
    other: u64,
    /// requests that came in while the interface had no address
    no_address: u64,
    /// answers the card took, answers it refused
    replied: u64,
    refused: u64,
    /// answers to our own questions
    answers_in: u64,
    /// the last request: asked-for address, sender address, sender MAC
    last: Option<([u8; 4], [u8; 4], [u8; 6])>,
}

static STATS: Mutex<Vec<Stats>> = Mutex::new(Vec::new());

fn count(n: usize, f: impl FnOnce(&mut Stats)) {
    crate::heap::kernel(|| {
        let mut v = STATS.lock();
        if v.len() <= n {
            v.resize(n + 1, Stats::default());
        }
        f(&mut v[n]);
    })
}

/// An ARP frame `f` (Ethernet, at least 42 bytes) of the host's network from interface `nic`.
pub(super) fn input(nic: Option<usize>, f: &[u8]) {
    let (op, sha, spa, tpa) = (u16::from_be_bytes([f[20], f[21]]), &f[22..28], &f[28..32], &f[38..42]);
    let mut ip = [0u8; 4];
    ip.copy_from_slice(spa);
    let mut m = [0u8; 6];
    m.copy_from_slice(sha);
    let mut target = [0u8; 4];
    target.copy_from_slice(tpa);
    let Some(n) = nic else { return };
    // the address of the interface the question came in on
    let Some(mine) = crate::dhcp::if_config(n).map(|c| c.ip) else {
        if op == 1 {
            count(n, |s| s.no_address += 1);
        }
        return;
    };
    // nur lernen, was uns betrifft: Antwort auf eine offene eigene Frage oder Anfrage an uns (gegen ARP-Fälschung/-Flut), und
    // nur von einem Gerät am Netz dieser Karte; wer sich ungefragt meldet, wird beim nächsten Paket gefragt
    let mut answered = false;
    if crate::route::neighbour(n, ip) {
        let mut t = NEIGHBOURS.lock();
        if op == 1 && target == mine {
            t.asked_us((n, ip), m);
        } else if op == 2 || target == ip {
            answered = t.answer((n, ip), Some(m), op == 2, true, crate::arch::uptime_ms());
        }
    }
    match op {
        1 if target == mine => {
            let sent = mac_of(n).map(|my| {
                let mut r = vec![0, 1, 8, 0, 6, 4, 0, 2];
                r.extend_from_slice(&my);
                r.extend_from_slice(&mine);
                r.extend_from_slice(&m);
                r.extend_from_slice(&ip);
                raw_send(n, &eth(m, my, 0x0806, &r))
            });
            count(n, |s| {
                s.for_me += 1;
                s.last = Some((target, ip, m));
                if sent == Some(true) {
                    s.replied += 1;
                } else {
                    s.refused += 1;
                }
            });
        }
        1 => count(n, |s| {
            s.other += 1;
            s.last = Some((target, ip, m));
        }),
        2 if answered => count(n, |s| s.answers_in += 1),
        _ => {}
    }
}

/// Another card has place `n` from now on: it knows nobody yet, and is counted from zero.
pub fn forget(n: usize) {
    moved(n);
    if let Some(s) = STATS.lock().get_mut(n) {
        *s = Stats::default();
    }
}

/// The ARP lines of interface `n` for `ultar_ipv4`.
pub fn text(n: usize) -> String {
    let s = STATS.lock().get(n).copied().unwrap_or_default();
    let ip = |a: [u8; 4]| alloc::format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]);
    let mut t = alloc::format!(
        "arp_requests_for_me={}\narp_requests_other={}\narp_requests_without_address={}\narp_replies_sent={}\narp_replies_refused={}\narp_answers_received={}\n",
        s.for_me, s.other, s.no_address, s.replied, s.refused, s.answers_in
    );
    if let Some((target, from, mac)) = s.last {
        t += &alloc::format!(
            "arp_last_request={} from {} {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n",
            ip(target),
            ip(from),
            mac[0],
            mac[1],
            mac[2],
            mac[3],
            mac[4],
            mac[5]
        );
    }
    t
}
