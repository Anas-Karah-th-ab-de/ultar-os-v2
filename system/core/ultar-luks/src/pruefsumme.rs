//! Prüfsumme je Block für das Datensegment (`ultar-integritaet`, P3.6): die Brücke von LUKS2
//! (Hauptschlüssel, `aes-xts-plain64`) zu den Marken – für den Installer, `ultar-luks format
//! --pruefsumme` und `decrypt`. Der Kern liest dieselbe Anordnung (`kernel/ultar-kern/src/crypt.rs`).

use crate::{Key, Sectors};
use ultar_integritaet::{kopf, nutzbar, Chiffre, Integritaet, Schluessel, SEKTOR};

/// Die Verschlüsselung der Datensektoren für `ultar-integritaet`.
pub struct Xts<'a>(pub &'a Sectors);

impl Chiffre for Xts<'_> {
    fn verschluesseln(&self, lba: u64, buf: &mut [u8]) {
        self.0.encrypt(lba, buf)
    }
    fn entschluesseln(&self, lba: u64, buf: &mut [u8]) {
        self.0.decrypt(lba, buf)
    }
}

/// Kopf (Sektor 0 des Segments) und Zugriff für ein Segment von `segment_bytes` Bytes.
pub fn anlegen(key: &Key, segment_bytes: u64) -> ([u8; SEKTOR], Integritaet) {
    let k = Schluessel::ableiten(&key[..]);
    let n = nutzbar(segment_bytes / SEKTOR as u64);
    (kopf(&k, n), Integritaet::neu(k, n))
}

/// Der Zugriff, wenn `head` (Sektor 0 des Segments) ein gültiger Kopf zu `key` ist.
pub fn oeffnen(key: &Key, head: &[u8; SEKTOR]) -> Option<Integritaet> {
    let k = Schluessel::ableiten(&key[..]);
    ultar_integritaet::kopf_pruefen(&k, head).map(|h| Integritaet::oeffnen(k, h))
}

/// Bytes, die ein Segment mit Prüfsummen für `daten_bytes` nutzbare Bytes braucht (Kopf, je 16
/// Datensektoren ein Markensektor).
pub fn segment_bytes(daten_bytes: u64) -> u64 {
    let s = daten_bytes.div_ceil(SEKTOR as u64);
    let gruppen = s.div_ceil(ultar_integritaet::JE_GRUPPE);
    (1 + gruppen * ultar_integritaet::GRUPPE) * SEKTOR as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmentgroesse_reicht_genau() {
        for d in [512u64, 8192, 1 << 20, (1 << 20) + 512, 3 << 30] {
            let seg = segment_bytes(d);
            assert!(nutzbar(seg / 512) * 512 >= d, "{d}");
            // one sector less is one group less (no room is wasted)
            assert!(nutzbar(seg / 512 - 1) * 512 < d.div_ceil(8192) * 8192);
        }
    }

    #[test]
    fn kopf_nur_mit_diesem_schluessel() {
        let a: Key = zeroize::Zeroizing::new([1u8; 64]);
        let b: Key = zeroize::Zeroizing::new([2u8; 64]);
        let (k, i) = anlegen(&a, 64 << 20);
        assert_eq!(oeffnen(&a, &k).map(|x| x.sektoren()), Some(i.sektoren()));
        assert!(oeffnen(&b, &k).is_none());
    }
}
