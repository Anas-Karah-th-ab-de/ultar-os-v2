//! A new address is looked for in the network before it is used (ARP, RFC 2131 §4.4.1, RFC 5227); the one from before the cable
//! was out counts again when the router it had is there (RFC 4436).

use super::*;

/// Questions for a new address, one every [`CHECK_MS`]; without an answer after the last one it is taken.
const CHECKS: u32 = 3;
pub(super) const CHECK_MS: u64 = 200;
/// Wait after an address somebody else has (RFC 2131 §3.1 step 5).
const DECLINED_MS: u64 = 10_000;

/// Questions to the router of before, one at every look (100 ms).
const ROUTER_ASKED: u8 = 5;

/// What an interface had before its cable was out: its configuration, and the hardware address of its router.
#[derive(Clone, Copy)]
pub(super) struct Before {
    cfg: Config,
    router: [u8; 6],
    asked: u8,
}

/// The cable of interface `n` went out or came in: where it is next, its address may be somebody else's. Until 26.12.2026 it was
/// used there until the server had given another, and the router took the packets of whoever has it for this device's.
pub(super) fn set_aside(n: usize) {
    let cfg = with_if(n, |s| {
        // (nothing new since the change before: the router of then is asked again)
        s.before.iter_mut().for_each(|b| b.asked = 0);
        s.cfg.filter(|_| s.fixed.is_none())
    });
    let Some(cfg) = cfg else { return };
    let router = crate::socket::arp_known(n, cfg.gw);
    with_if(n, |s| {
        s.cfg = None;
        s.before = router.map(|router| Before { cfg, router, asked: 0 });
    });
    settle_active();
}

/// Is interface `n` in the network of before? Only the router of that one gets the question: elsewhere nobody hears it, and
/// nobody learns from it that this device had the address.
pub(super) fn ask_router(n: usize) {
    let ask = |b: &mut Before| {
        b.asked += 1;
        *b
    };
    let Some(b) = with_if(n, |s| s.before.as_mut().filter(|b| b.asked < ROUTER_ASKED).map(ask)) else { return };
    // (not `if let`: the list would stay locked while the question is sent)
    let Some(mac) = NET.lock().get(n).map(|d| d.mac()) else { return };
    who_has(n, (b.router, mac), b.cfg.ip, b.cfg.gw);
}

/// "Who has `ip`?" without an address of our own (sender 0.0.0.0, RFC 5227 §2.1.1): nobody's table changes.
pub(super) fn arp_probe(n: usize, mac: [u8; 6], ip: [u8; 4]) {
    who_has(n, ([0xff; 6], mac), [0; 4], ip);
}

/// "Who has `ip`? Tell `from`", over interface `n` to one or all (`to`), from `mac`.
fn who_has(n: usize, (to, mac): ([u8; 6], [u8; 6]), from: [u8; 4], ip: [u8; 4]) {
    let mut a = vec![0, 1, 8, 0, 6, 4, 0, 1];
    a.extend_from_slice(&mac);
    a.extend_from_slice(&from);
    a.extend_from_slice(&[0; 6]);
    a.extend_from_slice(&ip);
    let f = eth(to, mac, 0x0806, &a);
    crate::net::count_tx(n, f.len());
    if let Some(d) = NET.lock().get_mut(n) {
        let _ = d.send(&f);
    }
}

/// The router of before answered in frame `f` on interface `n`: the address counts again, as long as its lease lasts.
fn same_network(n: usize, f: &[u8]) {
    let now = crate::arch::uptime_ms();
    let back = with_if(n, |s| {
        let answers = |b: &Before| f[20..22] == [0, 2] && f[22..28] == b.router && f[28..32] == b.cfg.gw;
        let b = s.before.take_if(|b| answers(b));
        let cfg = b.filter(|_| s.cfg.is_none() && s.fixed.is_none() && s.lease.is_some_and(|l| now < l.end)).map(|b| b.cfg);
        s.cfg = s.cfg.or(cfg);
        // the server is asked to go on with it; without its word the address goes when the lease is over
        if cfg.is_some() && matches!(s.phase, Phase::Selecting | Phase::Requesting) {
            s.phase = Phase::Renewing;
            s.offer = None;
            s.xid = new_xid();
            s.tries = 0;
            s.next_tx = 0;
        }
        cfg.is_some()
    });
    if back {
        settle_active();
        NET_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// An ARP frame on interface `n` while a new address is checked: whoever speaks for it – or asks for it
/// the same way at the same time – has it. The address is declined, DHCP starts again later.
pub(super) fn arp_seen(n: usize, f: &[u8]) {
    same_network(n, f);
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
pub(super) fn take_checked(n: usize, now: u64) {
    let taken = with_if(n, |s| {
        let over = s.phase == Phase::Checking && s.tries >= CHECKS && now >= s.next_tx;
        if over {
            s.cfg = s.candidate.take();
            s.before = None;
            s.phase = Phase::Bound;
        }
        over
    });
    if taken {
        crate::socket::arp_moved(n);
        settle_active();
        NET_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// The server gave `cfg`: a renewed address is in use here already, a new one is looked for in the
/// network first.
pub(super) fn granted(s: &mut IfState, cfg: Config) {
    if s.phase == Phase::Requesting {
        s.candidate = Some(cfg);
        s.phase = Phase::Checking;
        s.tries = 0;
        s.next_tx = 0;
    } else {
        s.cfg = Some(cfg);
        s.phase = Phase::Bound;
    }
}
