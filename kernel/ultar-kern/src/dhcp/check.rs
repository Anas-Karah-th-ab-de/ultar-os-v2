//! A new address is looked for in the network before it is used (ARP, RFC 2131 §4.4.1, RFC 5227).

use super::*;

/// Questions for a new address, one every [`CHECK_MS`]; without an answer after the last one it is taken.
const CHECKS: u32 = 3;
pub(super) const CHECK_MS: u64 = 200;
/// Wait after an address somebody else has (RFC 2131 §3.1 step 5).
const DECLINED_MS: u64 = 10_000;

/// "Who has `ip`?" without an address of our own (sender 0.0.0.0, RFC 5227 §2.1.1): nobody's table changes.
pub(super) fn arp_probe(n: usize, mac: [u8; 6], ip: [u8; 4]) {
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
pub(super) fn arp_seen(n: usize, f: &[u8]) {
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
