//! Die WLAN-Karte für nl80211 (`genl.rs`) und die Entwickler-Steuerung (`iwl_ctl.rs`), wo immer
//! ihr Treiber läuft: im Kern (`gen-iwl`, `iwl_dev`) oder als Prozess `ultar-wlantreiber` hinter
//! der WLAN-Brücke des Geräte-Handles (`svcdev/pci/wlan.rs`, OFFEN-PLAN 7.24 b). Dieselben
//! Aufrufe wie `iwl_dev`; der Prozess bekommt sie als Auftrag und antwortet.

use crate::svcdev::pci::wlan as bridge;
use alloc::string::String;
use alloc::vec::Vec;
pub use ultar_iwl_pcie::dev::{Event, ETH_P_PAE};
use ultar_iwl_pcie::host::{Order, Seen};
use ultar_iwl_pcie::{dev as kern, lauf};
use ultar_iwl_pcie::wire::{Answer, Request};
use ultar_iwl::frame::Bss;
use ultar_iwl::Mac;

/// Treibt der Kern die Karte (sonst, wenn überhaupt, ein Prozess).
fn in_kernel() -> bool {
    kern::present()
}

/// `Ok`, wenn der Prozess den Auftrag ausgeführt hat.
fn done(a: Result<Answer, String>) -> Result<(), String> {
    a.map(|_| ())
}

pub fn present() -> bool {
    in_kernel() || bridge::present()
}
/// Ereignisse warten auf nl80211, auch wenn die Karte abgemeldet ist oder der Treiberprozess gerade fehlt (sein Trennen).
pub fn events_waiting() -> bool {
    !in_kernel() && (lauf::left() || bridge::events_waiting())
}
pub fn mac() -> Option<Mac> {
    if in_kernel() {
        kern::mac()
    } else {
        bridge::mac()
    }
}
pub fn scan() -> Result<(), String> {
    if in_kernel() {
        kern::scan()
    } else {
        done(bridge::call(Request::Scan))
    }
}
pub fn scan_results() -> Vec<Bss> {
    if in_kernel() {
        return kern::scan_results();
    }
    match bridge::call(Request::ScanResults) {
        Ok(Answer::Bss(v)) => v,
        _ => Vec::new(),
    }
}
pub fn connect(bssid: Mac, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(), String> {
    if in_kernel() {
        kern::connect(bssid, ssid, rsn)
    } else {
        done(bridge::call(Request::Connect { bssid, ssid: ssid.to_vec(), rsn: rsn.map(|r| r.to_vec()) }))
    }
}
pub fn authenticate(bssid: Mac, algorithm: u16, transaction: u16, status: u16, body: &[u8]) -> Result<(), String> {
    if in_kernel() {
        kern::authenticate(bssid, algorithm, transaction, status, body)
    } else {
        done(bridge::call(Request::Authenticate { bssid, algorithm, transaction, status, body: body.to_vec() }))
    }
}
pub fn associate(bssid: Mac, ssid: &[u8], rsn: Option<&[u8]>, mfp: bool) -> Result<(), String> {
    if in_kernel() {
        kern::associate(bssid, ssid, rsn, mfp)
    } else {
        done(bridge::call(Request::Associate { bssid, ssid: ssid.to_vec(), rsn: rsn.map(|r| r.to_vec()), mfp }))
    }
}
pub fn disconnect(reason: u16) {
    if in_kernel() {
        kern::disconnect(reason)
    } else {
        let _ = bridge::call(Request::Disconnect { reason });
    }
}
/// Trennen ohne zu warten (aus der Netzabfrage); `false`: Karte belegt, später nochmal.
pub fn try_disconnect(reason: u16) -> bool {
    if in_kernel() {
        return kern::try_disconnect(reason);
    }
    bridge::send(Request::Disconnect { reason });
    true
}
pub fn send_eapol(to: Mac, eapol: &[u8], encrypt: bool) -> Result<(), String> {
    if in_kernel() {
        kern::send_eapol(to, eapol, encrypt)
    } else {
        done(bridge::call(Request::SendEapol { to, encrypt, frame: eapol.to_vec() }))
    }
}
pub fn install_key(group: bool, idx: u8, key: &[u8], rsc: u64) -> Result<(), String> {
    if in_kernel() {
        kern::install_key(group, idx, key, rsc)
    } else {
        done(bridge::call(Request::InstallKey { group, idx, rsc, key: key.to_vec() }))
    }
}
pub fn authorize() -> Result<(), String> {
    if in_kernel() {
        kern::authorize()
    } else {
        done(bridge::call(Request::Authorize))
    }
}
/// Ein Auftrag an die Karte als Zugangspunkt.
pub fn host(order: Order) -> Result<(), String> {
    if in_kernel() {
        ultar_iwl_pcie::host::order(order)
    } else {
        done(bridge::call(Request::Host(order)))
    }
}
/// Die Gäste des Zugangspunkts.
pub fn guests() -> Vec<Seen> {
    if in_kernel() {
        return ultar_iwl_pcie::host::guests();
    }
    match bridge::call(Request::Guests) {
        Ok(Answer::Guests(v)) => v,
        _ => Vec::new(),
    }
}
/// Ob auf dem Kanal ein eigenes Netz erlaubt ist: überall auf der Welt sind es 1 bis 11.
pub fn may_host(channel: u8) -> bool {
    (1..=11).contains(&channel)
}
/// Verbunden: BSSID, Kanal, Signal.
pub fn link() -> Option<(Mac, u8, i8)> {
    if in_kernel() {
        return kern::link();
    }
    match bridge::call(Request::Link) {
        Ok(Answer::Link(l)) => l,
        _ => None,
    }
}
/// Das nächste Ereignis für nl80211 (ohne zu warten).
pub fn try_next_event() -> Option<Event> {
    if in_kernel() {
        kern::try_next_event()
    } else {
        lauf::left_event().or_else(bridge::next_event)
    }
}
/// Zustand für `/proc/ultar/wlan`.
pub fn text() -> String {
    if in_kernel() {
        return kern::text();
    }
    match bridge::call(Request::Text) {
        Ok(Answer::Text(t)) => alloc::format!("driver process (ultar-wlantreiber)\n{t}"),
        _ => String::new(),
    }
}
