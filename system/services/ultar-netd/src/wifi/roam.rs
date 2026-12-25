//! On to a better access point of the same network (OFFEN-PLAN 4.3d): a house with several, an
//! office, the way from one room to another. While the one in use is weak the card looks around
//! every now and then – the connection stays meanwhile, the driver shares its time – and when
//! another one that carries the same name and the same security is clearly better, the connection
//! moves there and keeps its address. One that does not take this device is left alone for a while,
//! and the device goes back.
//!
//! Off unless the setting [`KEY`] says so: that needs two access points around a real card.

use super::choose::{best, rank};
use super::core::{Seen, WifiCore};
use super::join::Given;
use ultar_netproto::dhcp::Lease;

/// The setting.
pub const KEY: &str = "developer.wifi_roaming";
/// Weaker than this the access point in use is worth a look around (dBm).
const WEAK: i8 = -70;
/// By how much another one has to be better in the same kind of band (1/100 dB).
const BETTER_MBM: i32 = 800;
/// Pause between two looks: the first, and the longest it grows to (ms).
const FIRST_MS: u64 = 10_000;
const LONGEST_MS: u64 = 300_000;
/// After a move nothing moves for this long.
const REST_MS: u64 = 30_000;
/// How long an access point is left alone that did not take this device.
const AVOID_MS: u64 = 600_000;

/// Looking for a better access point, and moving to it.
#[derive(Default)]
pub(super) struct Roam {
    /// What the setting says.
    pub on: bool,
    looking: bool,
    next: u64,
    pause: u64,
    /// Where the connection goes just now.
    to: Option<[u8; 6]>,
    /// The address the connection takes along.
    pub lease: Option<Lease>,
    /// Those that did not take this device, and until when they are left alone.
    bad: Vec<([u8; 6], u64)>,
}

impl Roam {
    /// Whether the connection moves just now: its address stays.
    pub fn moving(&self) -> bool {
        self.to.is_some()
    }

    /// The access point to join among `all`: where the connection moves to, else the best of those
    /// that are not left alone – or of all, when there is no other.
    pub fn pick(&self, all: &[Seen], now: u64) -> Option<Seen> {
        if let Some(to) = self.to {
            return all.iter().find(|s| s.bss.bssid == to).cloned();
        }
        let others = all.iter().filter(|s| self.takes(s, now)).cloned();
        best(others).or_else(|| best(all.iter().cloned()))
    }

    /// Whether `s` is not one that is left alone.
    fn takes(&self, s: &Seen, now: u64) -> bool {
        !self
            .bad
            .iter()
            .any(|(b, until)| *b == s.bss.bssid && now < *until)
    }
}

/// Whether `a` is clearly better than an access point at `freq_mhz` heard with `mbm`.
fn clearly(a: &Seen, freq_mhz: u32, mbm: i32) -> bool {
    let (there, here) = (rank(a.bss.freq_mhz, a.bss.signal_mbm), rank(freq_mhz, mbm));
    (there.0 && !here.0) || (there.0 == here.0 && there.1 >= here.1 + BETTER_MBM)
}

impl WifiCore {
    /// Looks around when it is time, and notes how a move went.
    pub(super) fn roam(&mut self, now: u64) {
        if self.join.is_some() {
            return;
        }
        if let Some(to) = self.roam.to.take() {
            self.roam.lease = None;
            if self.link.is_none() {
                self.roam.bad.retain(|(b, until)| *b != to && now < *until);
                self.roam.bad.push((to, now + AVOID_MS));
                // the address was kept for the way; without a connection it is nobody's
                if let Some(i) = &self.iface {
                    let _ = self.ip.deconfigure(&i.name);
                }
            }
        }
        let weak = |l: &&super::link::Link| l.lease.is_some() && l.dbm.is_some_and(|d| d < WEAK);
        if !self.roam.on || self.link.as_ref().filter(weak).is_none() {
            self.roam.pause = 0;
            return;
        }
        if now < self.roam.next || self.scanning() {
            return;
        }
        self.roam.pause = (self.roam.pause * 2).clamp(FIRST_MS, LONGEST_MS);
        self.roam.next = now + self.roam.pause;
        self.roam.looking = true;
        self.start_scan(now);
    }

    /// A look around ended: moves on when another access point of this network is clearly better.
    pub(super) fn roam_after_scan(&mut self, now: u64) {
        if !std::mem::take(&mut self.roam.looking) || self.join.is_some() {
            return;
        }
        let Some(l) = &self.link else { return };
        let seen = self.seen();
        let here = seen
            .iter()
            .find(|s| s.bss.bssid == l.bssid)
            .map(|s| s.bss.signal_mbm);
        let here = here.unwrap_or_else(|| i32::from(l.dbm.unwrap_or(i8::MIN)) * 100);
        let same = |s: &&Seen| s.ssid == l.ssid && s.security == l.air.security;
        let others = seen.iter().filter(same).filter(|s| s.bss.bssid != l.bssid);
        let others = best(others.filter(|s| self.roam.takes(s, now)).cloned());
        let known = self.saved.get(&l.ssid).is_some();
        let better = others.filter(|s| known && clearly(s, l.air.freq_mhz, here));
        let Some(to) = better else { return };
        let ssid = l.ssid.clone();
        self.roam.to = Some(to.bss.bssid);
        self.roam.next = now + REST_MS;
        self.begin_join(ssid, Given::Nothing, false, None, None, now);
        // (should it not take this device: back at once)
        self.again.at = Some(now);
    }
}

#[cfg(test)]
#[path = "roam_tests.rs"]
mod tests;
