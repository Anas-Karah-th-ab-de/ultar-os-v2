//! Hubs behind the xHCI driver: their ports get power, what is plugged in is reset and attached,
//! and afterwards every hub is asked in turn whether a device came or left (one hub per look of
//! the hot-plug poll, so a dock with several hubs costs a few control transfers per second).
//! Without this only what was plugged in when the hub itself appeared would work: a keyboard
//! put into a dock later, or one that takes longer to start than the hub says, was never seen.

use super::{attach, r32, Hc, Lage};

/// Hub class requests (USB 2.0 §11.24.2): SET_FEATURE/CLEAR_FEATURE to a port, GET_STATUS of a port.
const TO_PORT: u8 = 0x23;
const FROM_PORT: u8 = 0xA3;
const SET_FEATURE: u8 = 3;
const CLEAR_FEATURE: u8 = 1;
const PORT_RESET: u16 = 4;
const PORT_POWER: u16 = 8;
/// Port status: connected, enabled, in reset; port change: connection.
const CONNECTED: u32 = 1;
const ENABLED: u32 = 2;
const IN_RESET: u32 = 1 << 4;
const C_CONNECTION: u32 = 1;
/// Change bits and the features that acknowledge them: connection, enable, reset and (USB 3)
/// warm reset, link state, configuration error.
const CHANGES: [(u32, u16); 6] = [(0, 16), (1, 17), (4, 20), (5, 29), (6, 25), (7, 26)];
/// Deepest hub below a root port that gets its ports served.
const MAX_DEPTH: u32 = 5;
/// The requests run in the timer interrupt of the first processor, the first ones without an answer
/// wait two seconds each ([`super::HURRY_MS`]), and a hub may name 255 ports: a new hub that has not
/// taken the power requests in this time (the third one without an answer) is not asked further …
const POWER_MS: u64 = 5_000;
/// … its start as a whole ends after this time (what is plugged in at the ports left over still
/// has its change bit set and is found by [`poll`]) …
const START_MS: u64 = 30_000;
/// … and a look that took longer than this, or got no answer, is broken off; the hub then has rest
/// for `REST` times as long. Else the core is away for minutes, and the watchdog restarts the
/// device after one.
const LOOK_MS: u64 = 1_000;
const REST: u64 = 20;

/// One hub.
#[derive(Clone, Copy)]
pub(super) struct Hub {
    pub slot: u32,
    pub ports: u32,
    /// Time its ports need after power (from the hub descriptor).
    pub pwr_ms: u64,
    /// A USB 3 hub (everything behind it is SuperSpeed).
    pub ss: bool,
    pub speed: u32,
    pub lage: Lage,
    /// A page for the answers of its requests (filled in by [`start`]).
    pub buf: u64,
    /// Time (ms since boot) before which [`poll`] does not ask it.
    pub again: u64,
}

impl Hub {
    /// Where the device at port `p` sits.
    fn child(&self, p: u32) -> Lage {
        let mut kind = self.lage;
        kind.route = self.lage.route | (p.min(15) << (4 * self.lage.depth));
        kind.depth = self.lage.depth + 1;
        kind
    }
}

/// Status and change words of port `p`.
fn status(hc: &mut Hc, hub: &Hub, p: u32) -> Option<(u32, u32)> {
    hc.control(hub.slot, FROM_PORT, 0, 0, p as u16, 4, hub.buf)?;
    let v = r32(hub.buf);
    Some((v & 0xffff, v >> 16))
}

/// Acknowledge the change bits that are set (only those: a hub answers an unknown feature with STALL).
fn acknowledge(hc: &mut Hc, hub: &Hub, p: u32) {
    let c = status(hc, hub, p).map(|x| x.1).unwrap_or(0);
    for (bit, feature) in CHANGES {
        if c & (1 << bit) != 0 && (hub.ss || bit < 5) {
            hc.control(hub.slot, TO_PORT, CLEAR_FEATURE, feature, p as u16, 0, 0);
        }
    }
}

/// Reset the device at port `p` and attach it.
fn bring_up(hc: &mut Hc, hub: &Hub, p: u32) {
    hc.control(hub.slot, TO_PORT, SET_FEATURE, PORT_RESET, p as u16, 0, 0);
    let mut ok = false;
    let end = crate::arch::uptime_ms() + LOOK_MS;
    for _ in 0..50 {
        crate::arch::sleep_us(10_000);
        if let Some((s, c)) = status(hc, hub, p) {
            if s & IN_RESET == 0 && (c & IN_RESET != 0 || s & ENABLED != 0) {
                ok = s & ENABLED != 0;
                break;
            }
        }
        if crate::arch::uptime_ms() > end {
            break;
        }
    }
    acknowledge(hc, hub, p);
    let mut kind = hub.child(p);
    if !ok {
        crate::kprintln!("[xhci] port {}: reset at the hub failed", kind.name());
        return;
    }
    let s = status(hc, hub, p).map(|x| x.0).unwrap_or(0);
    // speed: USB 3 hub → SuperSpeed; USB 2 hub: bit 9 low, bit 10 high, else full
    let cs = if hub.ss { 4 } else if s & (1 << 9) != 0 { 2 } else if s & (1 << 10) != 0 { 3 } else { 1 };
    if cs <= 2 && hub.speed == 3 {
        kind.tt_slot = hub.slot;
        kind.tt_port = p;
    }
    crate::arch::sleep_us(10_000); // recovery after the reset (USB 2.0 7.1.7.3)
    match attach(hc, kind, cs) {
        Ok(w) => crate::kprintln!("[xhci] Port {}: {w}", kind.name()),
        Err(e) => crate::kprintln!("[xhci] Port {}: {e}", kind.name()),
    }
}

/// Whether the time for the ports of a hub that appeared at `t0` is over.
fn late(hub: &Hub, t0: u64, ms: u64) -> bool {
    let late = crate::arch::uptime_ms() > t0 + ms;
    if late {
        crate::kprintln!("[xhci] hub {}: takes too long, its ports wait", hub.lage.name());
    }
    late
}

/// A hub appeared: power its ports and attach what is plugged in. From then on [`poll`] looks
/// at it.
pub(super) fn start(hc: &mut Hc, mut hub: Hub) {
    if hub.lage.depth >= MAX_DEPTH {
        return crate::kprintln!("[xhci] hub {}: nested too deep", hub.lage.name());
    }
    let Some(buf) = hc.pages.take(hub.slot, 1) else { return };
    hub.buf = buf;
    if !crate::heap::kernel(|| hc.hubs.try_reserve(1).is_ok()) {
        return;
    }
    hc.hubs.push(hub);
    let t0 = crate::arch::uptime_ms();
    for p in 1..=hub.ports {
        hc.control(hub.slot, TO_PORT, SET_FEATURE, PORT_POWER, p as u16, 0, 0);
        if late(&hub, t0, POWER_MS) {
            return;
        }
    }
    crate::arch::sleep_us((hub.pwr_ms.max(20) + 100) * 1000);
    for p in 1..=hub.ports {
        if late(&hub, t0, START_MS) {
            return;
        }
        let Some((s, _)) = status(hc, &hub, p) else {
            crate::kprintln!("[xhci] hub {} port {p}: status not readable", hub.lage.name());
            continue;
        };
        if s & CONNECTED != 0 {
            bring_up(hc, &hub, p);
        }
    }
}

/// Look at the next hub of the controller: a port whose connection changed loses what was
/// there and gets what is there now attached.
pub(super) fn poll(hc: &mut Hc) {
    if hc.hubs.is_empty() {
        return;
    }
    hc.next_hub = (hc.next_hub + 1) % hc.hubs.len();
    let (i, now) = (hc.next_hub, crate::arch::uptime_ms());
    let hub = hc.hubs[i];
    if now < hub.again {
        return;
    }
    for p in 1..=hub.ports {
        let answer = status(hc, &hub, p);
        let took = crate::arch::uptime_ms().saturating_sub(now);
        let Some((s, c)) = answer.filter(|_| took <= LOOK_MS) else {
            hc.hubs[i].again = now + took * (1 + REST);
            return;
        };
        if c & C_CONNECTION == 0 {
            continue;
        }
        acknowledge(hc, &hub, p);
        let name = hub.child(p).name();
        if super::hotplug::detach_at(hc, &name) > 0 {
            crate::kprintln!("[xhci] port {name}: device left");
        }
        if s & CONNECTED == 0 {
            continue;
        }
        crate::arch::sleep_us(100_000);
        if status(hc, &hub, p).is_some_and(|(s, _)| s & CONNECTED != 0) {
            bring_up(hc, &hub, p);
        }
        // the list may have changed (a hub behind this port): the next look goes on
        return;
    }
}
