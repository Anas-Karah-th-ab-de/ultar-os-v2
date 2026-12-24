//! Wann eine Karte im Kern als stehengeblieben gilt (OFFEN-PLAN 7.18): Sie nimmt Rahmen an und wird mit keinem fertig,
//! oder ein laufender Tonstrom kommt nicht vom Fleck. Der Treiber merkte davon nichts – er meldete eine Verbindung und
//! füllte den Ring, bis der Rechner neu gestartet wurde. Dieselbe Regel wie in den Treiberprozessen
//! (`ultar-netztreiber`, `sendewache.rs`): eine Frist, in der wenigstens eines fertig werden muss.

/// So lange darf eine Netzkarte bei bestehender Verbindung keinen Rahmen fertig melden. Großzügig: eine Gegenstelle, die
/// die Karte anhält (IEEE 802.3x), hält Rahmen ebenso zurück.
pub const NETZ_MS: u64 = 10_000;
/// So lange darf ein laufender Tonstrom an derselben Stelle stehen (ein Ring dauert 341 ms).
pub const TON_MS: u64 = 1_000;

/// Folgt einem Zähler, der weitergehen muss, solange Arbeit offen ist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wache {
    /// Stand des Zählers und wann er zuletzt weiterging (ms; `None`: nichts offen).
    marke: Option<(u64, u64)>,
}

impl Wache {
    /// Ein Blick zur Zeit `jetzt` (ms): `offen` – es gibt Arbeit, die fertig werden muss (bei einer Karte: Verbindung da und
    /// Rahmen unterwegs); `stand` – wie weit das Gerät ist. `true`: seit `frist` ms offen und keinen Schritt weiter.
    pub fn blick(&mut self, jetzt: u64, offen: bool, stand: u64, frist: u64) -> bool {
        if !offen {
            self.marke = None;
            return false;
        }
        match self.marke {
            Some((alt, seit)) if alt == stand => jetzt.saturating_sub(seit) >= frist,
            _ => {
                self.marke = Some((stand, jetzt));
                false
            }
        }
    }
}

/// Fortschritt eines Senderings mit `ring` Plätzen, die der Reihe nach belegt werden: `fertig` Rahmen waren fertig, von
/// `gesendet`; `platz(i)` sagt, ob das Gerät mit Platz `i` fertig ist. Höchstens ein Ring je Aufruf.
pub fn fertige(fertig: u64, gesendet: u64, ring: usize, platz: impl Fn(usize) -> bool) -> u64 {
    // (mehr als ein Ring unterwegs kann es nicht geben: was davor war, ist fertig)
    let mut n = fertig.max(gesendet.saturating_sub(ring as u64));
    while n < gesendet && platz((n % ring as u64) as usize) {
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_karte_die_nichts_fertig_meldet() {
        let mut w = Wache::default();
        assert!(!w.blick(1_000, true, 5, NETZ_MS));
        assert!(!w.blick(10_999, true, 5, NETZ_MS));
        assert!(w.blick(11_000, true, 5, NETZ_MS));
    }

    #[test]
    fn verkehr_ist_kein_stillstand() {
        // bei jedem Blick ist etwas unterwegs, aber immer etwas anderes
        let mut w = Wache::default();
        assert!((0..1000).all(|i| !w.blick(i * 1_000, true, i / 9, NETZ_MS)));
        // nichts unterwegs, danach beginnt die Frist neu
        assert!(!w.blick(2_000_000, false, 200, NETZ_MS));
        assert!(!w.blick(2_100_000, true, 200, NETZ_MS));
        assert!(!w.blick(2_109_999, true, 200, NETZ_MS));
        assert!(w.blick(2_110_000, true, 200, NETZ_MS));
    }

    #[test]
    fn ohne_verbindung_darf_ein_rahmen_warten() {
        let mut w = Wache::default();
        assert!(!w.blick(0, true, 1, NETZ_MS));
        assert!(!w.blick(60_000, false, 1, NETZ_MS));
        assert!(!w.blick(61_000, true, 1, NETZ_MS));
        assert!(!w.blick(70_999, true, 1, NETZ_MS));
        assert!(w.blick(71_000, true, 1, NETZ_MS));
    }

    #[test]
    fn fortschritt_im_ring() {
        // Rahmen 0..5 übergeben, 0..3 fertig
        assert_eq!(fertige(0, 5, 8, |i| i < 3), 3);
        assert_eq!(fertige(3, 5, 8, |_| false), 3);
        assert_eq!(fertige(3, 5, 8, |_| true), 5);
        assert_eq!(fertige(0, 0, 8, |_| true), 0);
        // der Ring lief um: ein Platz, der wieder belegt wurde, war fertig
        assert_eq!(fertige(3, 20, 8, |_| false), 12);
        assert_eq!(fertige(3, 20, 8, |i| i == 4), 13);
    }
}
