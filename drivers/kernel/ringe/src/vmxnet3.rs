//! VMware vmxnet3: Abschlusseinträge der Sende- und Empfangsringe (`Vmxnet3_TxCompDesc`, `Vmxnet3_RxCompDesc`).
//!
//! Beide nennen den Ringplatz, den sie abschließen, in 12 Bit – der Ring ist kleiner. Ein Platz hinter dem Ring
//! hieße fremden Kernspeicher als empfangenen Rahmen ausgeben, eine Länge über den Puffer hinaus ebenso.

/// Ein Rahmen, der angenommen werden darf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rahmen {
    /// Platz im Empfangsring.
    pub platz: usize,
    /// Länge in Bytes, 1..=Puffer.
    pub laenge: usize,
}

/// Empfangsabschluss aus den Wörtern 0 und 2: nur ganze Rahmen (Anfang und Ende in einem Puffer) ohne Fehler,
/// auf einem Platz des Rings (`plaetze`) und nicht länger als sein Puffer.
pub fn empfang(w0: u32, w2: u32, plaetze: usize, puffer: usize) -> Option<Rahmen> {
    let r = Rahmen {
        platz: (w0 & 0xfff) as usize,
        laenge: (w2 & 0x3fff) as usize,
    };
    let ganz = w0 & (0b11 << 14) == 0b11 << 14 && w2 & (1 << 14) == 0;
    (ganz && r.platz < plaetze && (1..=puffer).contains(&r.laenge)).then_some(r)
}

/// Sendeabschluss (Wort 0): wie viele Plätze ab dem ältesten belegten (`aeltester`, `belegt` Stück) damit fertig
/// sind; `None`: der genannte Platz ist gar nicht unterwegs.
pub fn gesendet(w0: u32, aeltester: usize, belegt: usize, plaetze: usize) -> Option<usize> {
    let platz = (w0 & 0xfff) as usize;
    if platz >= plaetze || aeltester >= plaetze {
        return None;
    }
    let n = (platz + plaetze - aeltester) % plaetze + 1;
    (n <= belegt).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    const GANZ: u32 = 0b11 << 14;

    #[test]
    fn platz_hinter_dem_ring_ist_kein_rahmen() {
        assert_eq!(
            empfang(GANZ | 31, 60, 32, 2048),
            Some(Rahmen {
                platz: 31,
                laenge: 60
            })
        );
        assert_eq!(empfang(GANZ | 32, 60, 32, 2048), None);
        assert_eq!(empfang(GANZ | 0xfff, 60, 32, 2048), None);
    }

    #[test]
    fn laenge_fehler_und_halbe_rahmen() {
        for (w0, w2) in [
            (GANZ, 0),
            (GANZ, 2049),
            (GANZ, 0x3fff),
            (GANZ, 60 | 1 << 14),
            (1 << 14, 60),
            (1 << 15, 60),
        ] {
            assert_eq!(empfang(w0, w2, 32, 2048), None, "{w0:#x} {w2:#x}");
        }
    }

    #[test]
    fn nur_was_unterwegs_ist_wird_fertig() {
        assert_eq!(gesendet(3, 1, 3, 32), Some(3));
        assert_eq!(gesendet(1, 30, 4, 32), Some(4));
        assert_eq!(gesendet(4, 1, 3, 32), None);
        assert_eq!(gesendet(0, 0, 0, 32), None);
        assert_eq!(gesendet(500, 1, 3, 32), None);
    }

    #[test]
    fn jede_eingabe_bleibt_im_ring() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..200_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            if let Some(r) = empfang(x as u32, (x >> 32) as u32, 32, 2048) {
                assert!(r.platz < 32 && r.laenge <= 2048);
            }
            let belegt = (x >> 40) as usize % 33;
            assert!(
                gesendet(x as u32, (x >> 50) as usize % 32, belegt, 32).is_none_or(|n| n <= belegt)
            );
        }
    }
}
