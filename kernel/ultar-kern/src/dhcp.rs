//! DHCP-Client des Kerns je Schnittstelle: Lease, Erneuerung (T1/T2), Ablauf, Neustart nach
//! Kabelwechsel, feste Adressen. Eine neue Adresse wird vor dem Gebrauch im Netz gesucht (ARP, RFC 2131
//! §4.4.1, RFC 5227): meldet sich ein anderes Gerät mit ihr, lehnt der Client sie ab (DECLINE) und
//! fragt nach zehn Sekunden neu. Zustand unter `/sys/class/net/<if>/ultar_ipv4` (lesen; schreiben:
//! `dhcp`, `renew`, `static <a.b.c.d>/<nn> [router|-] [dns[,dns2]]`).

use crate::driver::NET;
use crate::net::{active_nic, eth, ipv4, parse_ip, set_active_nic, udp, Config, CONFIG};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

fn dhcp_msg(mac: [u8; 6], xid: u32, typ: u8, ciaddr: [u8; 4], req_ip: Option<[u8; 4]>, server: Option<[u8; 4]>) -> Vec<u8> {
    let mut m = vec![0u8; 240];
    m[0] = 1; // Anfrage
    m[1] = 1; // Ethernet
    m[2] = 6;
    m[4..8].copy_from_slice(&xid.to_be_bytes());
    m[10] = 0x80; // Antwort als Rundsendung
    m[12..16].copy_from_slice(&ciaddr);
    m[28..34].copy_from_slice(&mac);
    m[236..240].copy_from_slice(&[99, 130, 83, 99]);
    m.extend_from_slice(&[53, 1, typ]);
    // client identifier: hardware type + MAC (the same lease after every restart)
    m.extend_from_slice(&[61, 7, 1]);
    m.extend_from_slice(&mac);
    if let Some(ip) = req_ip {
        m.extend_from_slice(&[50, 4]);
        m.extend_from_slice(&ip);
    }
    if let Some(s) = server {
        m.extend_from_slice(&[54, 4]);
        m.extend_from_slice(&s);
    }
    m.extend_from_slice(&[12, 5, b'u', b'l', b't', b'a', b'r']); // Rechnername
    m.extend_from_slice(&[55, 6, 1, 3, 6, 51, 58, 59]);
    m.push(255);
    m
}

/// A DHCP answer: type, offered address, configuration, server, lease times (seconds).
struct Reply {
    typ: u8,
    yiaddr: [u8; 4],
    cfg: Config,
    server: [u8; 4],
    lease: u32,
    t1: u32,
    t2: u32,
}

/// DHCP-Antwort auswerten (nur Antworten auf `xid`)
fn parse_dhcp(frame: &[u8], xid: u32) -> Option<Reply> {
    if frame.len() < 14 + 20 + 8 + 240 || u16::from_be_bytes([frame[12], frame[13]]) != 0x0800 {
        return None;
    }
    let ip = &frame[14..];
    let ihl = (ip[0] & 0xf) as usize * 4;
    if ip[9] != 17 || ip.len() < ihl + 8 {
        return None;
    }
    let u = &ip[ihl..];
    if u16::from_be_bytes([u[2], u[3]]) != 68 {
        return None;
    }
    let d = &u[8..];
    if d.len() < 240 || d[0] != 2 || u32::from_be_bytes([d[4], d[5], d[6], d[7]]) != xid || d[236..240] != [99, 130, 83, 99] {
        return None;
    }
    let yi = [d[16], d[17], d[18], d[19]];
    let mut r = Reply { typ: 0, yiaddr: yi, cfg: Config { ip: yi, ..Default::default() }, server: [d[20], d[21], d[22], d[23]], lease: 0, t1: 0, t2: 0 };
    let mut p = 240;
    while p < d.len() && d[p] != 255 {
        if d[p] == 0 {
            p += 1;
            continue;
        }
        if p + 1 >= d.len() {
            break;
        }
        let (o, l) = (d[p], d[p + 1] as usize);
        let v = d.get(p + 2..p + 2 + l)?;
        let be = |v: &[u8]| u32::from_be_bytes([v[0], v[1], v[2], v[3]]);
        match o {
            53 if l >= 1 => r.typ = v[0],
            1 if l >= 4 => r.cfg.mask.copy_from_slice(&v[..4]),
            3 if l >= 4 => r.cfg.gw.copy_from_slice(&v[..4]),
            6 if l >= 4 => {
                r.cfg.dns.copy_from_slice(&v[..4]);
                if l >= 8 {
                    r.cfg.dns2.copy_from_slice(&v[4..8]);
                }
            }
            54 if l >= 4 => r.server.copy_from_slice(&v[..4]),
            51 if l >= 4 => r.lease = be(v),
            58 if l >= 4 => r.t1 = be(v),
            59 if l >= 4 => r.t2 = be(v),
            _ => {}
        }
        p += 2 + l;
    }
    if r.cfg.mask == [0; 4] {
        // no mask option: the class default (RFC 2132 §3.3 leaves it to the client)
        r.cfg.mask = match yi[0] {
            0..=127 => [255, 0, 0, 0],
            128..=191 => [255, 255, 0, 0],
            _ => [255, 255, 255, 0],
        };
    }
    Some(r)
}

fn bcast_dhcp(n: usize, mac: [u8; 6], src: [u8; 4], msg: &[u8]) -> bool {
    let f = eth([0xff; 6], mac, 0x0800, &ipv4(src, [255; 4], 17, &udp(68, 67, msg)));
    crate::net::count_tx(n, f.len());
    NET.lock().get_mut(n).map(|d| d.send(&f).is_ok()).unwrap_or(false)
}

/// Where an interface stands with its IPv4 address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing started yet (the interface was just found).
    Idle,
    /// No cable / no carrier.
    NoLink,
    /// DHCP: DISCOVER sent, waiting for an offer.
    Selecting,
    /// DHCP: REQUEST for an offer sent.
    Requesting,
    /// DHCP: lease given; the network is asked whether somebody else has the address.
    Checking,
    /// DHCP: lease held.
    Bound,
    /// DHCP: T1 passed, renewing with the server.
    Renewing,
    /// DHCP: T2 passed, asking any server.
    Rebinding,
    /// Fixed address set by the network service.
    Static,
}

impl Phase {
    pub fn word(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::NoLink => "nolink",
            Phase::Selecting => "selecting",
            Phase::Requesting => "requesting",
            Phase::Checking => "checking",
            Phase::Bound => "bound",
            Phase::Renewing => "renewing",
            Phase::Rebinding => "rebinding",
            Phase::Static => "static",
        }
    }
}

#[derive(Clone, Copy)]
struct Lease {
    server: [u8; 4],
    secs: u32,
    t1: u64,
    t2: u64,
    end: u64,
}

/// IPv4 state of one interface (index as in `NET`).
#[derive(Clone, Copy)]
struct IfState {
    fixed: Option<Config>,
    phase: Phase,
    xid: u32,
    offer: Option<([u8; 4], [u8; 4])>,
    next_tx: u64,
    tries: u32,
    lease: Option<Lease>,
    cfg: Option<Config>,
    /// the configuration that comes into force when nobody answers for its address
    candidate: Option<Config>,
    /// link as seen at the last look (`None`: not looked yet)
    link: Option<bool>,
    link_changes: u32,
    /// metric set by the network service (`None`: automatic, from the link speed)
    metric_fixed: Option<u32>,
    /// the metric in force (looked at with the link, `tick`)
    metric: u32,
}

impl IfState {
    const NEW: IfState = IfState { fixed: None, phase: Phase::Idle, xid: 0, offer: None, next_tx: 0, tries: 0, lease: None, cfg: None, candidate: None, link: None, link_changes: 0, metric_fixed: None, metric: 25 };
}

/// Questions for a new address, one every [`CHECK_MS`]; without an answer after the last one it is taken.
const CHECKS: u32 = 3;
const CHECK_MS: u64 = 200;
/// Wait after an address somebody else has (RFC 2131 §3.1 step 5).
const DECLINED_MS: u64 = 10_000;

static IFS: Mutex<Vec<IfState>> = Mutex::new(Vec::new());
static LAST_TICK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Bumped whenever an address, a lease or a link changes (readers can tell new from old).
pub static NET_GEN: AtomicUsize = AtomicUsize::new(0);

fn with_if<R>(n: usize, f: impl FnOnce(&mut IfState) -> R) -> R {
    crate::heap::kernel(|| {
        let mut v = IFS.lock();
        while v.len() <= n {
            v.push(IfState::NEW);
        }
        f(&mut v[n])
    })
}

fn new_xid() -> u32 {
    0x554c_0000 ^ (crate::arch::zufall() as u32)
}

/// Start DHCP on interface `n` from the beginning (DISCOVER at the next look).
pub fn start_dhcp(n: usize) {
    with_if(n, |s| {
        s.fixed = None;
        s.phase = Phase::Selecting;
        s.xid = new_xid();
        s.offer = None;
        s.tries = 0;
        s.next_tx = 0;
    });
    NET_GEN.fetch_add(1, Ordering::Relaxed);
}

/// The interface that carries the default route (and the address sockets show without a
/// destination): among the linked interfaces with an address the one with a router and the
/// lowest metric; the one in use stays at equal metric.
fn settle_active() {
    let active = active_nic();
    let ifs = configs();
    let pick = ifs.iter().min_by_key(|(n, c, m)| (c.gw == [0; 4], *m, *n != active)).map(|(n, c, _)| (*n, *c));
    match pick {
        Some((n, c)) => {
            set_active_nic(n);
            *CONFIG.lock() = Some(c);
        }
        None => *CONFIG.lock() = None,
    }
}

/// The linked interfaces that hold an address: index, address, metric.
pub fn configs() -> Vec<(usize, Config, u32)> {
    crate::heap::kernel(|| IFS.lock().iter().enumerate().filter(|(_, s)| s.link != Some(false)).filter_map(|(n, s)| s.cfg.map(|c| (n, c, s.metric))).collect())
}

/// Sets the metric of interface `n` (`None`: automatic again).
pub fn set_metric(n: usize, metric: Option<u32>) {
    with_if(n, |s| {
        s.metric_fixed = metric;
        if let Some(m) = metric {
            s.metric = m;
        }
    });
    if metric.is_none() {
        refresh_metric(n); // the automatic value at once, not only at the next look
    }
    settle_active();
    NET_GEN.fetch_add(1, Ordering::Relaxed);
}

/// Fixed address on interface `n` (no DHCP until `start_dhcp`).
pub fn set_static(n: usize, cfg: Config) {
    with_if(n, |s| {
        s.fixed = Some(cfg);
        s.phase = Phase::Static;
        s.lease = None;
        s.offer = None;
        s.cfg = Some(cfg);
    });
    settle_active();
    NET_GEN.fetch_add(1, Ordering::Relaxed);
}

/// Ask the server for the lease again now (or start over without one).
pub fn renew(n: usize) {
    let bound = with_if(n, |s| {
        if s.fixed.is_some() {
            return true;
        }
        if s.lease.is_some() && s.phase == Phase::Bound {
            s.phase = Phase::Renewing;
            s.xid = new_xid();
            s.tries = 0;
            s.next_tx = 0;
            return true;
        }
        false
    });
    if !bound {
        start_dhcp(n);
    }
}

fn send_for(n: usize, s: &IfState) {
    let Some(mac) = NET.lock().get(n).map(|d| d.mac()) else { return };
    match s.phase {
        Phase::Selecting => {
            bcast_dhcp(n, mac, [0; 4], &dhcp_msg(mac, s.xid, 1, [0; 4], None, None));
        }
        Phase::Requesting => {
            if let Some((ip, srv)) = s.offer {
                bcast_dhcp(n, mac, [0; 4], &dhcp_msg(mac, s.xid, 3, [0; 4], Some(ip), Some(srv)));
            }
        }
        Phase::Checking => {
            if let Some(c) = s.candidate {
                arp_probe(n, mac, c.ip);
            }
        }
        Phase::Renewing | Phase::Rebinding => {
            if let Some(c) = s.cfg {
                bcast_dhcp(n, mac, c.ip, &dhcp_msg(mac, s.xid, 3, c.ip, None, None));
            }
        }
        _ => {}
    }
}

/// "Who has `ip`?" without an address of our own (sender 0.0.0.0, RFC 5227 §2.1.1): nobody's table changes.
fn arp_probe(n: usize, mac: [u8; 6], ip: [u8; 4]) {
    let mut a = vec![0, 1, 8, 0, 6, 4, 0, 1];
    a.extend_from_slice(&mac);
    a.extend_from_slice(&[0; 10]);
    a.extend_from_slice(&ip);
    let f = eth([0xff; 6], mac, 0x0806, &a);
    crate::net::count_tx(n, f.len());
    if let Some(d) = NET.lock().get_mut(n) {
        let _ = d.send(&f);
    }
}

/// An ARP frame on interface `n` while a new address is checked: whoever speaks for it – or asks for it
/// the same way at the same time – has it. The address is declined, DHCP starts again later.
fn arp_seen(n: usize, f: &[u8]) {
    let Some(ip) = with_if(n, |s| s.candidate.filter(|_| s.phase == Phase::Checking)).map(|c| c.ip) else { return };
    let Some(mac) = NET.lock().get(n).map(|d| d.mac()) else { return };
    let taken = f[28..32] == ip || f[28..32] == [0; 4] && f[38..42] == ip;
    if f[22..28] == mac || !taken {
        return;
    }
    let (xid, server) = with_if(n, |s| {
        let told = (s.xid, s.lease.map(|l| l.server));
        // (after a cable change the old address stays until the new one: the same one goes now)
        s.cfg = s.cfg.filter(|c| c.ip != ip);
        s.candidate = None;
        s.lease = None;
        s.phase = Phase::Selecting;
        s.xid = new_xid();
        s.tries = 0;
        s.next_tx = crate::arch::uptime_ms() + DECLINED_MS;
        told
    });
    settle_active();
    crate::kprintln!("[dhcp] {}.{}.{}.{} hat schon ein anderes Geraet: abgelehnt", ip[0], ip[1], ip[2], ip[3]);
    bcast_dhcp(n, mac, [0; 4], &dhcp_msg(mac, xid, 4, [0; 4], Some(ip), server));
    NET_GEN.fetch_add(1, Ordering::Relaxed);
}

/// The checked address comes into force when its last question stayed without an answer.
fn take_checked(n: usize, now: u64) {
    let taken = with_if(n, |s| {
        let over = s.phase == Phase::Checking && s.tries >= CHECKS && now >= s.next_tx;
        if over {
            s.cfg = s.candidate.take();
            s.phase = Phase::Bound;
        }
        over
    });
    if taken {
        settle_active();
        NET_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// Timers of interface `n`: retransmissions, T1/T2, the end of a lease.
fn dhcp_timers(n: usize, now: u64) {
    take_checked(n, now);
    let (send, state) = with_if(n, |s| {
        if let (Some(l), Phase::Bound | Phase::Renewing | Phase::Rebinding) = (s.lease, s.phase) {
            if now >= l.end {
                // lease over: the address goes, DHCP starts again
                s.cfg = None;
                s.lease = None;
                s.phase = Phase::Selecting;
                s.xid = new_xid();
                s.tries = 0;
                s.next_tx = 0;
            } else if s.phase == Phase::Bound && now >= l.t1 {
                s.phase = Phase::Renewing;
                s.xid = new_xid();
                s.tries = 0;
                s.next_tx = 0;
            } else if s.phase == Phase::Renewing && now >= l.t2 {
                s.phase = Phase::Rebinding;
                s.tries = 0;
                s.next_tx = 0;
            }
        }
        if !matches!(s.phase, Phase::Selecting | Phase::Requesting | Phase::Checking | Phase::Renewing | Phase::Rebinding) || now < s.next_tx {
            return (false, *s);
        }
        if s.phase == Phase::Requesting && s.tries >= 4 {
            s.phase = Phase::Selecting;
            s.offer = None;
            s.tries = 0;
        }
        // 1, 2, 4, 8 s, then every 16 s (RFC 2131 §4.1); renewing: every 10 s
        let wait = match s.phase {
            Phase::Renewing | Phase::Rebinding => 10_000,
            Phase::Checking => CHECK_MS,
            _ => 1000u64 << s.tries.min(4),
        };
        s.tries += 1;
        s.next_tx = now + wait;
        (true, *s)
    });
    if send {
        send_for(n, &state);
    }
}

/// A frame received on interface `n`: `true` if it was a DHCP answer for it.
pub fn input(n: usize, f: &[u8]) -> bool {
    if f.len() >= 42 && f[12..14] == [8, 6] {
        arp_seen(n, f);
        return false;
    }
    // fast path: only UDP to port 68
    if f.len() < 14 + 20 + 8 || f[12..14] != [8, 0] || f[23] != 17 {
        return false;
    }
    let ihl = (f[14] & 0xf) as usize * 4;
    if f.len() < 14 + ihl + 4 || f[14 + ihl + 2..14 + ihl + 4] != [0, 68] {
        return false;
    }
    // the answer sets address, router and name server: a damaged one is dropped like any datagram
    let whole = crate::firewall::ipv4(&f[14..]).is_some_and(|k| ultar_tcp::checksum::udp(k.quelle, k.ziel, &f[14 + k.inhalt..14 + k.ende]).is_some());
    if !whole {
        crate::firewall::beschaedigt();
        return true;
    }
    let xid = with_if(n, |s| s.xid);
    let Some(r) = parse_dhcp(f, xid) else { return true };
    let now = crate::arch::uptime_ms();
    let mut changed = false;
    with_if(n, |s| match (s.phase, r.typ) {
        (Phase::Selecting, 2) => {
            s.offer = Some((r.yiaddr, r.server));
            s.phase = Phase::Requesting;
            s.tries = 0;
            s.next_tx = 0;
        }
        (Phase::Requesting | Phase::Renewing | Phase::Rebinding, 5) => {
            let secs = if r.lease == 0 { 3600 } else { r.lease };
            let t1 = if r.t1 == 0 || r.t1 >= secs { secs / 2 } else { r.t1 };
            let t2 = if r.t2 == 0 || r.t2 >= secs || r.t2 <= t1 { secs / 8 * 7 } else { r.t2 };
            let ms = |x: u32| now + x as u64 * 1000;
            let mut cfg = r.cfg;
            if cfg.ip == [0; 4] {
                cfg.ip = r.yiaddr;
            }
            // a renewed address is in use here already; a new one is looked for in the network first
            let new = s.phase == Phase::Requesting;
            s.lease = Some(Lease { server: r.server, secs, t1: ms(t1), t2: ms(t2), end: if r.lease == u32::MAX { u64::MAX } else { ms(secs) } });
            s.offer = None;
            if new {
                s.candidate = Some(cfg);
                s.phase = Phase::Checking;
                s.tries = 0;
                s.next_tx = 0;
            } else {
                s.cfg = Some(cfg);
                s.phase = Phase::Bound;
            }
            changed = true;
        }
        (Phase::Requesting | Phase::Renewing | Phase::Rebinding, 6) => {
            // NAK: the address is not ours (any more)
            s.cfg = None;
            s.lease = None;
            s.phase = Phase::Selecting;
            s.xid = new_xid();
            s.tries = 0;
            s.next_tx = now + 500;
            changed = true;
        }
        _ => {}
    });
    if changed {
        settle_active();
        NET_GEN.fetch_add(1, Ordering::Relaxed);
    }
    true
}

/// Look at every interface: link changes, DHCP timers, answers on interfaces other than the
/// active one (the socket layer reads the active one). Called from the network poll; does
/// its work at most every 100 ms.
pub fn tick() {
    let now = crate::arch::uptime_ms();
    let last = LAST_TICK.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 100 || LAST_TICK.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let count = NET.lock().len();
    for n in 0..count {
        let (link, detached) = match NET.lock().get(n) {
            Some(d) => (d.link().unwrap_or(true), d.detached()),
            None => continue,
        };
        if detached {
            release_detached(n);
            continue;
        }
        let (was, phase, fixed) = with_if(n, |s| (s.link, s.phase, s.fixed));
        if was != Some(link) {
            with_if(n, |s| {
                s.link = Some(link);
                if was.is_some() {
                    s.link_changes += 1;
                }
            });
            NET_GEN.fetch_add(1, Ordering::Relaxed);
            if !link {
                with_if(n, |s| s.phase = Phase::NoLink);
                settle_active(); // the default route moves to an interface that still has a link
            } else if let Some(c) = fixed {
                set_static(n, c);
            } else if was.is_some() || phase == Phase::Idle || phase == Phase::NoLink {
                // cable (back) in: ask for an address (the server gives the old one again)
                start_dhcp(n);
            }
        }
        if !link {
            continue;
        }
        refresh_metric(n);
        dhcp_timers(n, now);
    }
}

/// The automatic metric of interface `n` follows its link speed (a wireless link changes it with
/// the signal); a change moves the default route.
fn refresh_metric(n: usize) {
    let Some((speed, wireless)) = NET.lock().get(n).map(|d| (d.metric_mbit(), d.name().starts_with("wl"))) else { return };
    let auto = crate::route::auto_metric(speed, wireless);
    let changed = with_if(n, |s| {
        let m = s.metric_fixed.unwrap_or(auto);
        let c = s.metric != m;
        s.metric = m;
        c && s.cfg.is_some()
    });
    if changed {
        settle_active();
        NET_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// Interface `n` was unplugged: its address goes with it, so the default route moves to an interface
/// that is still there.
fn release_detached(n: usize) {
    if !with_if(n, |s| s.cfg.is_some()) {
        return;
    }
    with_if(n, |s| {
        s.cfg = None;
        s.lease = None;
        s.offer = None;
        s.link = Some(false);
        s.phase = Phase::NoLink;
    });
    crate::route::forget(n);
    settle_active();
    NET_GEN.fetch_add(1, Ordering::Relaxed);
}

/// How long `dhcp` waits for an answer; the start shortens it, `tick` goes on in the background.
pub static DHCP_WAIT_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(4500);

/// Adresse per DHCP holen (Discover → Offer → Request → Ack), wartend (Start, Kommando `dhcp`)
pub fn dhcp(n: usize) -> Option<Config> {
    NET.lock().get(n)?;
    start_dhcp(n);
    let end = crate::arch::uptime_ms() + DHCP_WAIT_MS.load(Ordering::Relaxed);
    let mut buf = [0u8; 2048];
    while crate::arch::uptime_ms() < end {
        dhcp_timers(n, crate::arch::uptime_ms());
        let got = NET.lock().get_mut(n).and_then(|d| d.recv(&mut buf));
        match got {
            Some(len) => {
                crate::net::count_rx(n, len);
                input(n, &buf[..len]);
            }
            None => crate::arch::pause(),
        }
        if with_if(n, |s| s.phase == Phase::Bound) {
            let link = NET.lock().get(n).and_then(|d| d.link()).unwrap_or(true);
            with_if(n, |s| s.link = Some(link));
            set_active_nic(n);
            settle_active();
            return with_if(n, |s| s.cfg);
        }
    }
    None
}

/// Try DHCP on every present, linked network interface. This keeps Ethernet
/// fallback working on laptops/docks when eth0 is not the cable-facing NIC.
/// Interfaces without an answer keep trying in the background (`tick`).
pub fn dhcp_all() -> Option<(usize, Config)> {
    let count = NET.lock().len();
    for n in 0..count {
        let (linked, detached) = NET.lock().get(n).map(|d| (d.link().unwrap_or(true), d.detached())).unwrap_or((false, true));
        if detached {
            continue;
        }
        with_if(n, |s| s.link = Some(linked));
        if linked {
            if let Some(c) = dhcp(n) {
                return Some((n, c));
            }
        } else {
            with_if(n, |s| s.phase = Phase::NoLink);
        }
    }
    None
}

/// How often the link of interface `n` came or went since it was found.
pub fn link_changes(n: usize) -> u32 {
    with_if(n, |s| s.link_changes)
}

/// The address interface `n` holds (DHCP or static), whether or not it is the active one.
pub fn if_config(n: usize) -> Option<Config> {
    with_if(n, |s| s.cfg)
}

mod text;
pub use text::{ipv4_text, ipv4_write};
