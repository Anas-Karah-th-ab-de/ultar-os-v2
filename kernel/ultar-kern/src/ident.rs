//! `/proc/ultar/ident`: feste Merkmale der Hardware als Zeilen `art=wert` – System-UUID und
//! Seriennummern aus SMBIOS, die festen MAC-Adressen der Netzkarten und die Seriennummern der
//! Platten. `ultar-ident` (system/core/ultar-ident, `AnchorSet::from_kernel`) speichert davon nur
//! verschlüsselte Prüfwerte. Die Rohwerte sind Seriennummern: die Datei ist nur für root lesbar
//! (Modus 0400, perm.rs) und steht nie in `/proc/ultar/geraet`. Platzhalter der Firmware filtert
//! `ultar-ident` selbst. Eine IMEI kennt der Kern nicht (kein Modem-Treiber im Kern).

use crate::driver::{BLOCK, NET};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Pfad der Datei (procfs.rs liefert sie, perm.rs gibt ihr den Modus)
pub const PFAD: &str = "/proc/ultar/ident";

/// Treiber, deren MAC-Adresse aus der Hardware selbst kommt (EEPROM/NVM der Karte). Nicht dabei:
/// virtuelle Karten (virtio, vmxnet3) und USB-Tethering (RNDIS/ECM; Handys würfeln die Adresse).
const FESTE_MAC: [&str; 3] = ["gen-intel-eth", "gen-ixgbe", "gen-iwl"];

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
    for (art, wert) in [
        ("product_serial", &k.produkt_serie),
        ("board_serial", &k.board_serie),
    ] {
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
    BLOCK
        .lock()
        .iter()
        .filter_map(|b| b.serial())
        .map(|s| sauber(&s))
        .filter(|s| !s.is_empty())
        .map(|s| format!("disk={s}"))
        .collect()
}

/// SMBIOS-UUID im üblichen 8-4-4-4-12-Format, Großbuchstaben. `le`: SMBIOS ≥ 2.6 legt die ersten
/// drei Felder (4, 2 und 2 Byte) little-endian ab (DMTF SMBIOS 3.x, 7.2.1), ältere big-endian.
pub fn uuid_text(raw: &[u8; 16], le: bool) -> String {
    let mut b = *raw;
    if le {
        b[0..4].reverse();
        b[4..6].reverse();
        b[6..8].reverse();
    }
    let hex =
        |r: core::ops::Range<usize>| b[r].iter().map(|x| format!("{x:02X}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

/// MAC-Adresse als `aa:bb:cc:dd:ee:ff`
pub fn mac_text(m: &[u8; 6]) -> String {
    m.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Eine vom Hersteller vergebene Einzeladresse: nicht leer, nicht Gruppenadresse (Bit 0) und nicht
/// lokal verwaltet (Bit 1 – zufällige und virtuelle Adressen, z. B. QEMUs 52:54:00:…)
pub fn fest(m: &[u8; 6]) -> bool {
    *m != [0; 6] && m[0] & 0b11 == 0
}

/// Ein Wert auf einer Zeile: nur sichtbare ASCII-Zeichen und Leerzeichen, außen ohne Leerraum
fn sauber(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .collect();
    String::from(t.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: [u8; 16] = [
        0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ];

    #[test]
    fn uuid_ab_smbios_2_6_little_endian() {
        assert_eq!(
            uuid_text(&RAW, true),
            "00112233-4455-6677-8899-AABBCCDDEEFF"
        );
    }

    #[test]
    fn uuid_vor_smbios_2_6_wie_gelesen() {
        assert_eq!(
            uuid_text(&RAW, false),
            "33221100-5544-7766-8899-AABBCCDDEEFF"
        );
    }

    #[test]
    fn nur_feste_mac() {
        assert!(fest(&[0x00, 0x1b, 0x21, 0x0a, 0x0b, 0x0c]));
        assert!(!fest(&[0x52, 0x54, 0x00, 0x12, 0x34, 0x56]));
        assert!(!fest(&[0x01, 0x00, 0x5e, 0, 0, 1]));
        assert!(!fest(&[0; 6]));
        assert_eq!(
            mac_text(&[0x00, 0x1b, 0x21, 0x0a, 0x0b, 0xff]),
            "00:1b:21:0a:0b:ff"
        );
    }
}
