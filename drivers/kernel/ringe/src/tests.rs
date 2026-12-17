//! Feste Fälle und Zufalls-Fuzzing (xorshift, `FUZZ_ITERS` Durchläufe, Startwert `FUZZ_SEED`).

use crate::e1000::{Empfang, Rx, DD, EOP};
use crate::nvme::{cid_of, einordnen, Eintrag};
use crate::virtq::{pending, Bad, Offen};
use crate::xhci::{gueltig, EV_CMD, EV_TRANSFER};

/// Kleiner Zufallsgenerator (xorshift64*), damit die Tests ohne Abhängigkeit auskommen.
struct Zufall(u64);

impl Zufall {
    fn neu() -> Self {
        let seed = std::env::var("FUZZ_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0x5eed_u64);
        Zufall(seed | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn u32(&mut self) -> u32 {
        (self.next() >> 32) as u32
    }
    /// Meist kleine Werte (nahe an den Grenzen), manchmal beliebige.
    fn klein(&mut self, grenze: u32) -> u32 {
        if self.next().is_multiple_of(4) {
            self.u32()
        } else {
            self.u32() % (grenze + 2)
        }
    }
}

fn durchlaeufe() -> usize {
    std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20_000)
}

#[test]
fn used_idx_jump_is_rejected() {
    assert_eq!(pending(5, 3, 8), Ok(2));
    assert_eq!(pending(3, 0xfffe, 8), Ok(5)); // Überlauf des 16-Bit-Zählers
    assert_eq!(pending(12, 3, 8), Err(Bad::IndexJump));
    assert_eq!(pending(2, 3, 8), Err(Bad::IndexJump)); // Rückwärts = riesiger Sprung
}

#[test]
fn only_offered_heads_complete_once() {
    let mut slots = [None; 4];
    let mut o = Offen::new(&mut slots);
    assert_eq!(o.take(1, 0), Err(Bad::Head)); // nie angeboten
    o.offer(1, 2048);
    assert!(o.is_out(1));
    assert_eq!(o.take(1, 60), Ok((1, 60)));
    assert_eq!(o.take(1, 60), Err(Bad::Head)); // doppelt
    assert_eq!(o.take(4, 0), Err(Bad::Head)); // außerhalb
    assert_eq!(o.take(u32::MAX, 0), Err(Bad::Head));
    o.offer(2, 100);
    assert_eq!(o.take(2, 101), Err(Bad::Length));
    assert!(!o.is_out(2)); // abgegeben, nur die Länge war falsch
}

#[test]
fn fuzz_virtq() {
    let mut z = Zufall::neu();
    for _ in 0..durchlaeufe() / 100 {
        let size = 1 + (z.next() % 256) as u16;
        let mut slots = vec![None; size as usize];
        let mut modell: Vec<Option<u32>> = vec![None; size as usize];
        let mut o = Offen::new(&mut slots);
        for _ in 0..100 {
            if z.next().is_multiple_of(2) {
                let head = (z.next() % size as u64) as u16;
                let w = z.klein(4096);
                o.offer(head, w);
                modell[head as usize] = Some(w);
            } else {
                let (id, len) = (z.klein(size as u32), z.klein(4096));
                let erwartet = match modell.get(id as usize).copied().flatten() {
                    None => Err(Bad::Head),
                    Some(w) if len > w => Err(Bad::Length),
                    Some(_) => Ok((id as u16, len)),
                };
                assert_eq!(o.take(id, len), erwartet, "id {id} len {len} size {size}");
                if erwartet != Err(Bad::Head) {
                    modell[id as usize] = None;
                }
            }
        }
        let (u, l) = (z.next() as u16, z.next() as u16);
        if let Ok(n) = pending(u, l, size) {
            assert!(n <= size);
        }
    }
}

#[test]
fn nvme_stale_completion_is_not_mine() {
    let cmd = 0x02 | (7 << 16);
    assert_eq!(cid_of(cmd), 7);
    // Abschluss für CID 6 (Wartezeit früher abgelaufen) beim Warten auf CID 7
    assert_eq!(
        einordnen(0, 3 | (1 << 16), 6 | (1 << 16), 7, 1, 64),
        Eintrag::Veraltet
    );
    let e = einordnen(42, 3 | (1 << 16), 7 | (1 << 16) | (0x2 << 17), 7, 1, 64);
    assert!(matches!(e, Eintrag::Meiner(a) if a.dw0 == 42 && a.status == 2));
    assert_eq!(einordnen(0, 64 | (1 << 16), 7, 7, 1, 64), Eintrag::Falsch); // SQ-Kopf außerhalb
    assert_eq!(einordnen(0, 3 | (2 << 16), 7, 7, 1, 64), Eintrag::Falsch); // fremde Warteschlange
}

#[test]
fn fuzz_nvme() {
    let mut z = Zufall::neu();
    for _ in 0..durchlaeufe() {
        let (cid, sqid) = (z.klein(70) as u16, z.klein(3) as u16);
        let dw2 = z.klein(70) | (z.klein(3) << 16);
        let dw3 = z.klein(70) | (z.u32() & 0xffff_0000);
        match einordnen(z.u32(), dw2, dw3, cid, sqid, 64) {
            Eintrag::Meiner(a) => {
                assert_eq!(dw3 as u16, cid);
                assert_eq!((dw2 >> 16) as u16, sqid);
                assert!((dw2 as u16) < 64);
                assert_eq!(a.status, (dw3 >> 17) as u16);
            }
            Eintrag::Veraltet => assert_ne!(dw3 as u16, cid),
            Eintrag::Falsch => assert!((dw2 >> 16) as u16 != sqid || dw2 as u16 >= 64),
        }
    }
}

fn steuerwort(typ: u32, slot: u32, ep: u32) -> u32 {
    (slot << 24) | ((ep & 0x1f) << 16) | (typ << 10) | 1
}

#[test]
fn xhci_events_out_of_range_are_dropped() {
    assert!(gueltig(steuerwort(EV_TRANSFER, 1, 1), 8));
    assert!(gueltig(steuerwort(EV_TRANSFER, 8, 31), 8));
    assert!(!gueltig(steuerwort(EV_TRANSFER, 0, 1), 8));
    assert!(!gueltig(steuerwort(EV_TRANSFER, 9, 1), 8));
    assert!(!gueltig(steuerwort(EV_TRANSFER, 255, 3), 8));
    assert!(!gueltig(steuerwort(EV_TRANSFER, 2, 0), 8));
    assert!(gueltig(steuerwort(EV_CMD, 0, 0), 8));
    assert!(!gueltig(steuerwort(EV_CMD, 200, 0), 8));
}

#[test]
fn fuzz_xhci() {
    let mut z = Zufall::neu();
    for _ in 0..durchlaeufe() {
        let (c, max) = (z.u32(), 1 + z.klein(32));
        if gueltig(c, max) {
            let (slot, ep) = (c >> 24, (c >> 16) & 0x1f);
            match (c >> 10) & 0x3f {
                EV_TRANSFER => assert!((1..=max).contains(&slot) && ep >= 1),
                EV_CMD => assert!(slot <= max),
                _ => {}
            }
        }
    }
}

#[test]
fn e1000_split_frame_is_dropped_whole() {
    let mut rx = Rx::default();
    assert_eq!(rx.einordnen(0, 0, 60, 2048), Empfang::Leer);
    assert_eq!(rx.einordnen(DD | EOP, 0, 60, 2048), Empfang::Rahmen(60));
    assert_eq!(rx.einordnen(DD, 0, 2048, 2048), Empfang::Verwerfen); // erster Teil
    assert_eq!(rx.einordnen(DD | EOP, 0, 100, 2048), Empfang::Verwerfen); // Rest
    assert_eq!(rx.einordnen(DD | EOP, 0, 100, 2048), Empfang::Rahmen(100));
    assert_eq!(rx.einordnen(DD | EOP, 0x01, 100, 2048), Empfang::Verwerfen); // CRC
    assert_eq!(rx.einordnen(DD | EOP, 0, 2049, 2048), Empfang::Verwerfen);
    assert_eq!(rx.einordnen(DD | EOP, 0, 0, 2048), Empfang::Verwerfen);
}

#[test]
fn fuzz_e1000() {
    let mut z = Zufall::neu();
    let mut rx = Rx::default();
    let mut mitten = false; // Modell: gerade in einem Rahmen über mehrere Deskriptoren
    for _ in 0..durchlaeufe() {
        let (st, err, len) = (z.next() as u8 & 0x03, z.next() as u8, z.klein(2100) as u16);
        let r = rx.einordnen(st, err, len, 2048);
        if st & DD == 0 {
            assert_eq!(r, Empfang::Leer);
            continue;
        }
        if let Empfang::Rahmen(n) = r {
            assert!(!mitten && st & EOP != 0 && err & crate::e1000::FEHLER == 0);
            assert!((1..=2048).contains(&n) && n == len as usize);
        }
        mitten = st & EOP == 0;
    }
}

#[test]
fn rtl8169_only_whole_frames_without_errors() {
    use crate::rtl8169::*;
    assert_eq!(einordnen(OWN | FS | LS | 64, 2048), Empfang::Leer);
    assert_eq!(einordnen(FS | LS | 64, 2048), Empfang::Rahmen(60));
    assert_eq!(einordnen(EOR | FS | LS | 64, 2048), Empfang::Rahmen(60));
    assert_eq!(
        einordnen(FS | 2048, 2048),
        Empfang::Verwerfen,
        "erster Teil"
    );
    assert_eq!(
        einordnen(LS | 100, 2048),
        Empfang::Verwerfen,
        "letzter Teil"
    );
    assert_eq!(
        einordnen(FS | LS | RES | 64, 2048),
        Empfang::Verwerfen,
        "Fehler"
    );
    assert_eq!(
        einordnen(FS | LS | 2049, 2048),
        Empfang::Verwerfen,
        "länger als der Puffer"
    );
    assert_eq!(
        einordnen(FS | LS | 17, 2048),
        Empfang::Verwerfen,
        "kürzer als Kopf und CRC"
    );
    assert_eq!(einordnen(FS | LS | 18, 2048), Empfang::Rahmen(14));
}

#[test]
fn fuzz_rtl8169() {
    use crate::rtl8169::*;
    let mut z = Zufall::neu();
    for _ in 0..durchlaeufe() {
        let opts1 = if z.next().is_multiple_of(2) {
            z.u32()
        } else {
            (z.u32() & 0xf020_0000) | z.klein(2100)
        };
        match einordnen(opts1, 2048) {
            Empfang::Leer => assert!(opts1 & OWN != 0),
            Empfang::Rahmen(n) => {
                assert!(opts1 & OWN == 0 && opts1 & FS != 0 && opts1 & LS != 0 && opts1 & RES == 0);
                assert!((14..=2048 - CRC).contains(&n) && n + CRC == (opts1 & LEN) as usize);
            }
            Empfang::Verwerfen => assert!(opts1 & OWN == 0),
        }
    }
}

#[test]
fn rtl8139_heads() {
    use crate::rtl8139::*;
    assert_eq!(einordnen(ROK, UNFERTIG), Kopf::Warten);
    assert_eq!(
        einordnen(ROK, 64),
        Kopf::Rahmen {
            len: 60,
            schritt: 68
        }
    );
    assert_eq!(
        einordnen(ROK, 65),
        Kopf::Rahmen {
            len: 61,
            schritt: 72
        }
    );
    assert_eq!(einordnen(0, 64), Kopf::Neustart, "ohne ROK");
    assert_eq!(einordnen(ROK | 0x04, 64), Kopf::Neustart, "CRC");
    assert_eq!(einordnen(ROK, 17), Kopf::Neustart);
    assert_eq!(einordnen(ROK, (MAX + 1) as u16), Kopf::Neustart);
    assert_eq!(
        einordnen(ROK, MAX as u16),
        Kopf::Rahmen {
            len: 1518,
            schritt: 1528
        }
    );
}

#[test]
fn fuzz_rtl8139() {
    use crate::rtl8139::*;
    let mut z = Zufall::neu();
    for _ in 0..durchlaeufe() {
        let (st, len) = (z.u32() as u16, z.klein(1600) as u16);
        match einordnen(st, len) {
            Kopf::Warten => assert_eq!(len, UNFERTIG),
            Kopf::Rahmen { len: n, schritt } => {
                assert!(st & ROK != 0 && st & FEHLER == 0);
                assert!(
                    (14..=1518).contains(&n)
                        && schritt % 4 == 0
                        && schritt >= n + CRC + 4
                        && schritt <= n + CRC + 7
                );
            }
            Kopf::Neustart => {}
        }
    }
}
