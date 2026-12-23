//! Echtzeituhr (CMOS, MC146818): Sekunde bis Jahr stehen in sechs Registern, die nur zusammen gelten.
//!
//! Die Uhr stellt sie einmal je Sekunde weiter; das Bit UIP (Register 0x0A, Bit 7) kündigt das mindestens 244 µs
//! vorher an. Wer UIP einmal prüft und dann liest, kann trotzdem mitten in die Umstellung geraten: eine angehaltene
//! virtuelle CPU oder eine SMI zwischen zwei Registern genügt. Um 23:59:59 am 31.12. läge die Zeit dann um eine
//! Minute bis ein Jahr falsch, und die Uhr wird nur einmal beim Start gelesen. Hier gilt ein Stand erst, wenn zwei
//! Lesungen hintereinander gleich sind und dazwischen keine Umstellung angekündigt war (wie `mach_get_cmos_time` und
//! `mc146818_avoid_UIP` in Linux).

/// Register 0x0A, Bit 7: die Uhr stellt gleich weiter.
const UIP: u8 = 0x80;
/// Register 0x0B: Werte binär (sonst BCD), Stunden 0–23 (sonst 1–12 mit Bit 7 für nachmittags).
const BINAER: u8 = 4;
const H24: u8 = 2;
/// Versuche, bis der letzte Stand genommen wird (eine Uhr, die nie stillsteht, hält den Start nicht auf).
const VERSUCHE: u32 = 100_000;

/// Ein Stand der Uhr, umgerechnet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    /// Jahr (2000–2099).
    pub jahr: u16,
    /// Monat 1–12.
    pub monat: u8,
    /// Tag 1–31.
    pub tag: u8,
    /// Stunde 0–23.
    pub stunde: u8,
    /// Minute 0–59.
    pub minute: u8,
    /// Sekunde 0–59.
    pub sekunde: u8,
}

/// Liest die Uhr über `r` (Registernummer → Wert). `None`: die Register enthalten keine Uhrzeit.
pub fn lesen(mut r: impl FnMut(u8) -> u8) -> Option<Stand> {
    let mut vorher = None;
    let mut roh = [0; 6];
    for _ in 0..VERSUCHE {
        if r(0x0a) & UIP != 0 {
            vorher = None;
            continue;
        }
        roh = [0u8, 2, 4, 7, 8, 9].map(&mut r);
        if vorher == Some(roh) {
            break;
        }
        vorher = Some(roh);
    }
    umrechnen(roh, r(0x0b))
}

/// Rechnet die Registerwerte (Sekunde, Minute, Stunde, Tag, Monat, Jahr) nach Register 0x0B `b` um.
fn umrechnen(roh: [u8; 6], b: u8) -> Option<Stand> {
    let wert = |v: u8| {
        if b & BINAER != 0 {
            Some(v)
        } else {
            (v & 0xf <= 9 && v >> 4 <= 9).then_some((v >> 4) * 10 + (v & 0xf))
        }
    };
    let stunde = if b & H24 != 0 {
        wert(roh[2])?
    } else {
        // 12 Uhr nachts ist 12 ohne, 12 Uhr mittags 12 mit Bit 7
        let h = wert(roh[2] & 0x7f)?;
        if !(1..=12).contains(&h) {
            return None;
        }
        h % 12 + if roh[2] & 0x80 != 0 { 12 } else { 0 }
    };
    let s = Stand {
        jahr: 2000 + wert(roh[5])? as u16,
        monat: wert(roh[4])?,
        tag: wert(roh[3])?,
        stunde,
        minute: wert(roh[1])?,
        sekunde: wert(roh[0])?,
    };
    let gilt = s.jahr < 2100
        && (1..=12).contains(&s.monat)
        && (1..=31).contains(&s.tag)
        && s.stunde < 24
        && s.minute < 60
        && s.sekunde < 60;
    gilt.then_some(s)
}

impl Stand {
    /// Sekunden seit 1970 (Tage nach Howard Hinnant).
    pub fn sekunden(&self) -> u64 {
        let (j, m) = if self.monat <= 2 {
            (self.jahr as u64 - 1, self.monat as u64 + 9)
        } else {
            (self.jahr as u64, self.monat as u64 - 3)
        };
        let aera = j / 400;
        let jda = j - aera * 400;
        let tdj = (153 * m + 2) / 5 + self.tag as u64 - 1;
        let tda = jda * 365 + jda / 4 - jda / 100 + tdj;
        (aera * 146_097 + tda - 719_468) * 86_400
            + self.stunde as u64 * 3600
            + self.minute as u64 * 60
            + self.sekunde as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 31.12.2026 23:59:59 und eine Sekunde später, BCD, 24 Stunden.
    const ALT: [u8; 6] = [0x59, 0x59, 0x23, 0x31, 0x12, 0x26];
    const NEU: [u8; 6] = [0, 0, 0, 1, 1, 0x27];

    fn feld(reg: u8) -> usize {
        [0u8, 2, 4, 7, 8, 9].iter().position(|&x| x == reg).unwrap()
    }

    /// Eine Uhr, die nach `nach` Zugriffen weiterstellt; `uip`: mit Ankündigung ein Zugriff davor.
    fn stand(nach: usize, uip: bool) -> Stand {
        let mut n = 0;
        lesen(|reg| {
            n += 1;
            match reg {
                0x0a if uip && n + 1 == nach => UIP,
                0x0a => 0,
                0x0b => H24,
                _ if n > nach => NEU[feld(reg)],
                _ => ALT[feld(reg)],
            }
        })
        .unwrap()
    }

    #[test]
    fn die_umstellung_zwischen_zwei_registern_mischt_nie() {
        let (alt, neu) = (1_798_761_599, 1_798_761_600);
        for uip in [false, true] {
            for nach in 0..40 {
                let s = stand(nach, uip).sekunden();
                assert!(s == alt || s == neu, "nach {nach} Zugriffen: {s}");
            }
        }
        assert_eq!(stand(0, false).sekunden(), neu);
        // Gegenprobe: UIP einmal geprüft, dann der Reihe nach gelesen (so las der Kern bis 23.12.2026) mischt
        let einmal = |nach: usize| {
            let mut n = 0;
            let roh = [0u8, 2, 4, 7, 8, 9].map(|reg| {
                n += 1;
                if n > nach {
                    NEU[feld(reg)]
                } else {
                    ALT[feld(reg)]
                }
            });
            umrechnen(roh, H24).unwrap().sekunden()
        };
        assert_eq!(einmal(1), alt + 60, "eine Minute vor");
        assert!((1..6).all(|nach| einmal(nach) != alt && einmal(nach) != neu));
    }

    #[test]
    fn zwoelf_stunden_binaer_und_unsinn() {
        let h = |v, b| {
            umrechnen([0, 0, v, 1, 1, if b & BINAER != 0 { 26 } else { 0x26 }], b).map(|s| s.stunde)
        };
        assert_eq!(
            [h(0x12, 0), h(0x92, 0), h(0x01, 0), h(0x91, 0)],
            [Some(0), Some(12), Some(1), Some(23)]
        );
        assert_eq!([h(23, BINAER | H24), h(0x23, H24)], [Some(23), Some(23)]);
        assert_eq!([h(0x24, H24), h(0x1a, H24), h(0x13, 0), h(0, 0)], [None; 4]);
        // eine Uhr, die nicht da ist (lauter Einsen), und eine, die nie zur Ruhe kommt, enden beide
        assert_eq!(lesen(|_| 0xff), None);
        let mut n = 0u8;
        let _ = lesen(|reg| {
            n = n.wrapping_add(1);
            if reg == 0x0a {
                0
            } else {
                n
            }
        });
    }
}
