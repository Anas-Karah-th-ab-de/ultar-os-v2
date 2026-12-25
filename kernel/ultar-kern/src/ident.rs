//! `/proc/ultar/ident`: feste Merkmale der Hardware als Zeilen `art=wert` – System-UUID und
//! Seriennummern aus SMBIOS, die festen MAC-Adressen der Netzkarten und die Seriennummern der fest
//! eingebauten Platten (NVMe, SATA; mit Absicht nicht USB, SD und virtio-blk, `BlockDev::serial`).
//! `ultar-ident` (system/core/ultar-ident, `AnchorSet::from_kernel`) speichert davon nur
//! verschlüsselte Prüfwerte. Die Rohwerte sind Seriennummern: die Datei ist nur für root lesbar
//! (Modus 0400, perm.rs) und steht nie in `/proc/ultar/geraet`. Platzhalter der Firmware filtert
//! `ultar-ident` selbst. Eine IMEI kennt der Kern nicht (kein Modem-Treiber im Kern).

mod text;

use crate::driver::{BLOCK, NET};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use text::{fest, mac_text, sauber, uuid_text};

/// Pfad der Datei (procfs.rs liefert sie, perm.rs gibt ihr den Modus)
pub const PFAD: &str = "/proc/ultar/ident";

/// Treiber, deren MAC-Adresse aus der Hardware selbst kommt (EEPROM/NVM der Karte). Nicht dabei:
/// virtuelle Karten (virtio, vmxnet3) und USB-Tethering (RNDIS/ECM; Handys würfeln die Adresse).
const FESTE_MAC: [&str; 4] = ["gen-intel-eth", "gen-ixgbe", "gen-iwl", "wlantreiber"];

/// Inhalt der Datei
pub fn text() -> String {
    let mut zeilen = smbios_zeilen();
    zeilen.extend(mac_zeilen());
    zeilen.extend(platten_zeilen());
    zeilen.iter().map(|z| format!("{z}\n")).collect()
}

fn smbios_zeilen() -> Vec<String> {
    let k = crate::geraet::kennung();
    let mut v = Vec::new();
    if let Some(raw) = k.uuid {
        v.push(format!("smbios_uuid={}", uuid_text(&raw, k.uuid_le)));
    }
    for (art, wert) in [("product_serial", &k.produkt_serie), ("board_serial", &k.board_serie)] {
        let wert = sauber(wert);
        if !wert.is_empty() {
            v.push(format!("{art}={wert}"));
        }
    }
    v
}

fn mac_zeilen() -> Vec<String> {
    NET.lock()
        .iter()
        .filter(|d| !d.detached() && FESTE_MAC.contains(&d.driver()))
        .map(|d| d.mac())
        .filter(fest)
        .map(|m| format!("mac={}", mac_text(&m)))
        .collect()
}

fn platten_zeilen() -> Vec<String> {
    BLOCK.lock().iter().filter_map(|b| b.serial()).map(|s| sauber(&s)).filter(|s| !s.is_empty()).map(|s| format!("disk={s}")).collect()
}
