//! Der IPv4-Kopf, Absender, die es nicht gibt, und Sockets, die nur die Loopback bedienen.

use super::*;

fn paket(laenge: u16, frag: u16, inhalt: &[u8]) -> Vec<u8> {
    let mut p = vec![0x45, 0, 0, 0, 0, 1, 0, 0, 64, UDP, 0, 0];
    p[2..4].copy_from_slice(&laenge.to_be_bytes());
    p[6..8].copy_from_slice(&frag.to_be_bytes());
    p.extend_from_slice(&FREMD);
    p.extend_from_slice(&GERAET);
    p.extend_from_slice(inhalt);
    p
}

#[test]
fn ein_gewoehnlicher_kopf_wird_gelesen() {
    // 0x4000 = „nicht zerlegen“: so sendet auch der eigene Kern
    for frag in [0, 0x4000] {
        let k = ipv4(&paket(30, frag, &[7; 26])).unwrap();
        assert_eq!((k.quelle, k.ziel, k.proto), (FREMD, GERAET, UDP));
        assert_eq!((k.inhalt, k.ende), (20, 30), "Füllbytes gehören nicht dazu");
    }
    let k = ipv4(&paket(u16::MAX, 0, &[7; 8])).unwrap();
    assert_eq!(k.ende, 28, "nie hinter den empfangenen Bytes");
}

#[test]
fn bruchstuecke_werden_verworfen() {
    for frag in [0x2000, 0x0001, 0x1fff, 0x2001, 0x6000] {
        assert_eq!(ipv4(&paket(28, frag, &[0; 8])), None, "{frag:#x}");
    }
}

#[test]
fn kaputte_koepfe_werden_verworfen() {
    let gut = paket(28, 0, &[0; 8]);
    assert!(ipv4(&gut).is_some());
    for n in 0..20 {
        assert_eq!(ipv4(&gut[..n]), None, "{n} Bytes");
    }
    // Fassung 6, 0 und 5; Kopflänge 0, 16 und länger als das Paket
    for erstes in [0x65, 0x05, 0x55, 0x40, 0x44, 0x4f] {
        let mut p = gut.clone();
        p[0] = erstes;
        assert_eq!(ipv4(&p), None, "{erstes:#x}");
    }
    assert_eq!(ipv4(&paket(19, 0, &[0; 8])), None, "Gesamtlänge gelogen");
}

#[test]
fn beliebige_bytes_ergeben_nie_grenzen_ausserhalb_des_pakets() {
    let mut s = 0x9e37_79b9u32;
    let mut gelesen = 0;
    for i in 0..200_000usize {
        let mut p = paket(28, 0, &[0; 20]);
        p.truncate(16 + i % 25);
        for _ in 0..2 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let at = s as usize % p.len();
            p[at] = (s >> 24) as u8;
        }
        if let Some(k) = ipv4(&p) {
            assert!(20 <= k.inhalt && k.inhalt <= k.ende && k.ende <= p.len());
            gelesen += 1;
        }
    }
    assert!(gelesen > 1000, "auch gültige dabei: {gelesen}");
}

#[test]
fn absender_die_es_nicht_gibt_kommen_nicht_von_der_karte() {
    for q in [
        [0, 0, 0, 0],
        [0, 1, 2, 3],
        [224, 0, 0, 251],
        [239, 1, 1, 1],
        [240, 0, 0, 1],
        [255, 255, 255, 255],
    ] {
        assert!(!von_karte_gueltig(q, GERAET), "{q:?}");
    }
    // Empfänger Rundruf und Gruppe sind gültig (mDNS), ebenso die Ränder der Absender
    for z in [[255, 255, 255, 255], [224, 0, 0, 251]] {
        assert!(von_karte_gueltig(FREMD, z), "{z:?}");
    }
    for q in [[1, 0, 0, 1], [223, 255, 255, 254]] {
        assert!(von_karte_gueltig(q, GERAET), "{q:?}");
    }
}

#[test]
fn ein_an_die_loopback_gebundener_socket_nimmt_nur_loopback() {
    assert!(gebunden_fuer(LOOPBACK, LOOPBACK));
    assert!(gebunden_fuer(LOOPBACK, [127, 0, 0, 53]));
    assert!(!gebunden_fuer(LOOPBACK, GERAET));
    assert!(!gebunden_fuer(LOOPBACK, [255, 255, 255, 255]));
    // an alle oder an die Adresse des Geräts gebunden: wie bisher
    for lip in [[0; 4], GERAET] {
        for ziel in [GERAET, LOOPBACK, [224, 0, 0, 251]] {
            assert!(gebunden_fuer(lip, ziel), "{lip:?} {ziel:?}");
        }
    }
}
