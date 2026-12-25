//! Die Unterbrechung eines xHCI-Controllers für Tastatur und Zeiger (4.7b), als reine Logik.
//!
//! Erster Entwurf (bis 04.12.2026): der Handler holte die Eingabeberichte selbst im
//! Unterbrechungskontext ab (`pump_input`); am Beelink fror damit das System ein, sobald sich der
//! Zeiger bewegte. Neuer Entwurf: der Handler **quittiert nur** (USBSTS.EINT, IMAN.IP), merkt sich
//! „angemeldet“ und weckt; abgeholt wird ausschließlich im Takt von Kern 0 (`irq::timer_pump`),
//! auf demselben Weg wie ohne Unterbrechung. Der [`Waechter`] zählt dabei, ob die Unterbrechung
//! hält, was sie verspricht:
//!
//! * findet der Takt neue Berichte und war eine Unterbrechung angemeldet, gilt das als Lieferung;
//! * findet er sie, bevor ihre Unterbrechung kommen konnte ([`Meldung::Unterwegs`]), ist das kein
//!   Versäumnis: der Controller hält sie höchstens 250 µs nach der vorigen zurück (Moderation), und Kern 0
//!   schaut, solange jemand zeigt, ebenso oft nach. Am G1 lief dabei das USB-Mikrofon und meldete sich in
//!   jeder Millisekunde kurz vor der Maus: 110 von 188 Funden sahen deshalb wie Versäumnisse aus (25.12.2026);
//! * findet er neue Berichte ohne jede Unterbrechung (obwohl schon welche kamen), hat sie
//!   die Berichte verpasst; nach [`VERPASST_MAX`] solchen Funden gilt sie nicht mehr als verlässlich.
//!
//! Das schnelle Abfragen (Kern 0 alle 250 µs, solange jemand tippt oder zeigt) bleibt in jedem
//! Fall: abgeholt wird nur im Takt, also braucht eine flüssige Bewegung den schnellen Takt –
//! [`Waechter::schnell`] hängt deshalb nicht davon ab, ob die Unterbrechung liefert.

/// Funde ohne angemeldete Unterbrechung, ab denen sie nicht mehr als verlässlich gilt.
pub const VERPASST_MAX: u32 = 3;
/// So lange gilt eine Lieferung als „gerade eben“, und so lange nach dem letzten Bericht wird
/// schnell abgefragt (Millisekunden).
pub const FRISCH_MS: u64 = 500;

/// Was der Takt bei einem Blick über die Unterbrechung weiß.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meldung {
    /// Seit dem letzten Takt kam mindestens eine.
    Kam,
    /// Sie kann noch nicht da sein: der Controller hält sie zurück, oder sie wartet, bis der Takt fertig ist.
    Unterwegs,
    /// Keine kam und keine steht an.
    Keine,
}

/// Was die Unterbrechungen eines Controllers bisher taten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Waechter {
    /// Unterbrechungen, die der Takt schon gesehen hat
    gesehen: u64,
    /// Funde neuer Berichte ohne angemeldete Unterbrechung
    verpasst: u32,
    /// Takte, in denen eine angemeldete Unterbrechung neue Berichte brachte
    geliefert: u64,
    /// Funde neuer Berichte kurz vor ihrer Unterbrechung
    unterwegs: u64,
    /// Zeitpunkt der letzten Lieferung (ms seit Start; 0: nie)
    zuletzt_ms: u64,
}

impl Waechter {
    /// Ein Wächter ohne Vorgeschichte.
    pub const fn new() -> Self {
        Self {
            gesehen: 0,
            verpasst: 0,
            geliefert: 0,
            unterwegs: 0,
            zuletzt_ms: 0,
        }
    }

    /// Ein Takt hat abgeholt: `meldung` = was seit dem letzten Takt von einer Unterbrechung zu sehen war
    /// (der Handler setzt es, der Takt nimmt es weg), `zaehler` = alle
    /// Unterbrechungen bisher, `neu` = die Abholung brachte neue Berichte.
    pub fn takt(&mut self, meldung: Meldung, zaehler: u64, neu: bool, jetzt_ms: u64) {
        let je_eine = zaehler > 0 || self.gesehen > 0;
        match meldung {
            _ if !neu => {}
            Meldung::Kam => {
                self.geliefert += 1;
                self.zuletzt_ms = jetzt_ms.max(1);
            }
            Meldung::Unterwegs => self.unterwegs += 1,
            Meldung::Keine if je_eine => self.verpasst = self.verpasst.saturating_add(1),
            Meldung::Keine => {}
        }
        self.gesehen = zaehler;
    }

    /// Ob die Unterbrechung gerade Berichte bringt und als verlässlich gilt.
    pub fn liefert(&self, jetzt_ms: u64) -> bool {
        self.zuletzt_ms != 0
            && self.verpasst < VERPASST_MAX
            && jetzt_ms.saturating_sub(self.zuletzt_ms) < FRISCH_MS
    }

    /// Ob Kern 0 schnell abfragen soll: ein Bericht vor weniger als [`FRISCH_MS`] (`zuletzt_ms`
    /// 0: nie). Mit oder ohne Unterbrechung – abgeholt wird nur im Takt.
    pub fn schnell(&self, zuletzt_bericht_ms: u64, jetzt_ms: u64) -> bool {
        zuletzt_bericht_ms != 0 && jetzt_ms.saturating_sub(zuletzt_bericht_ms) < FRISCH_MS
    }

    /// Funde mit Unterbrechung, kurz vor ihr und ohne sie.
    pub fn zahlen(&self) -> (u64, u64, u32) {
        (self.geliefert, self.unterwegs, self.verpasst)
    }
}

#[cfg(test)]
mod tests {
    use super::Meldung::{Kam, Keine, Unterwegs};
    use super::*;

    #[test]
    fn eine_angemeldete_unterbrechung_mit_berichten_ist_eine_lieferung() {
        let mut w = Waechter::new();
        w.takt(Kam, 1, true, 1000);
        assert!(w.liefert(1000) && w.liefert(1499));
        assert!(!w.liefert(1500));
        assert_eq!(w.zahlen(), (1, 0, 0));
    }

    #[test]
    fn berichte_ohne_unterbrechung_zaehlen_als_verpasst_erst_wenn_je_eine_kam() {
        let mut w = Waechter::new();
        // ohne Unterbrechung (abgeschaltet oder nie eingerichtet): Abfragen wie bisher, kein Befund
        for t in 0..10 {
            w.takt(Keine, 0, true, 100 + t);
        }
        assert_eq!(w.zahlen(), (0, 0, 0));
        // nach der ersten Unterbrechung ist ein Fund ohne sie ein Versäumnis
        w.takt(Kam, 1, true, 200);
        assert!(w.liefert(200));
        for i in 0..VERPASST_MAX {
            assert!(w.liefert(201 + u64::from(i)), "noch verlässlich nach {i}");
            w.takt(Keine, 1, true, 201 + u64::from(i));
        }
        assert!(!w.liefert(210));
        assert_eq!(w.zahlen(), (1, 0, VERPASST_MAX));
    }

    #[test]
    fn ein_bericht_kurz_vor_seiner_unterbrechung_ist_nicht_verpasst() {
        let mut w = Waechter::new();
        w.takt(Kam, 1, true, 100);
        // ein Mikrofon, das jede Millisekunde meldet: der Takt findet die Maus fast immer zuerst
        for t in 0..50 {
            w.takt(Unterwegs, 1, true, 101 + t);
        }
        assert_eq!(w.zahlen(), (1, 50, 0));
        assert!(w.liefert(200), "sie gilt weiter als verlässlich");
    }

    #[test]
    fn ein_takt_ohne_neue_berichte_aendert_nichts() {
        let mut w = Waechter::new();
        w.takt(Kam, 5, false, 100);
        w.takt(Keine, 5, false, 200);
        assert_eq!(w.zahlen(), (0, 0, 0));
        assert!(!w.liefert(200));
    }

    #[test]
    fn schnell_abgefragt_wird_nach_jedem_bericht_auch_mit_unterbrechung() {
        let mut w = Waechter::new();
        assert!(!w.schnell(0, 10_000));
        assert!(w.schnell(9_600, 10_000));
        assert!(!w.schnell(9_500, 10_000));
        // Gegenprobe zum ersten Entwurf: eine liefernde Unterbrechung schaltet das schnelle Abfragen
        // nicht ab (dort holte der Handler ab, hier nur der Takt)
        w.takt(Kam, 1, true, 9_900);
        assert!(w.liefert(10_000) && w.schnell(9_900, 10_000));
    }
}
