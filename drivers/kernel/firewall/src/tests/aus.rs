//! Ausgehende Sperren: standardmäßig ist alles erlaubt, die Loopback nie gesperrt.

use super::{satz, LOOPBACK};
use crate::*;

#[test]
fn zu_viele_sperren() {
    let mut r = Regeln::new();
    for port in 1..=MAX_SPERREN as u16 {
        r.befehl(&format!("sperre udp {port}")).unwrap();
    }
    assert_eq!(r.befehl("sperre ziel 1.2.3.4"), Err(Fehler::ZuVieleSperren));
    assert!(r.ausgehend(TCP, [1, 2, 3, 4], 80));
    assert!(
        r.befehl("sperre udp 1").is_ok(),
        "eine vorhandene Sperre zählt nicht doppelt"
    );
    assert_eq!(r.sperren().len(), MAX_SPERREN);
}

#[test]
fn ausgehend_ist_ohne_sperre_alles_erlaubt() {
    let r = Regeln::new();
    for (an, port) in [
        ([8, 8, 8, 8], 53),
        ([255, 255, 255, 255], 67),
        ([93, 184, 216, 34], 443),
        ([10, 79, 0, 1], 47810),
    ] {
        assert!(
            r.ausgehend(UDP, an, port) && r.ausgehend(TCP, an, port),
            "{an:?}:{port}"
        );
    }
}

#[test]
fn sperre_eines_ports_gilt_fuer_jeden_empfaenger() {
    let r = satz(&["sperre 25", "sperre udp 1900"]);
    assert!(!r.ausgehend(TCP, [192, 0, 2, 9], 25));
    assert!(!r.ausgehend(TCP, [8, 8, 8, 8], 25));
    assert!(r.ausgehend(UDP, [8, 8, 8, 8], 25), "sperre 25 ist nur TCP");
    assert!(
        r.ausgehend(TCP, [8, 8, 8, 8], 587),
        "Nachbarports bleiben frei"
    );
    assert!(!r.ausgehend(UDP, [239, 255, 255, 250], 1900));
}

#[test]
fn sperre_eines_ziels_gilt_fuer_jedes_protokoll_und_jeden_port() {
    let r = satz(&["sperre ziel 169.254.169.254", "sperre ziel 10.1.2.3/8"]);
    for port in [80, 443, 53] {
        assert!(!r.ausgehend(TCP, [169, 254, 169, 254], port));
        assert!(!r.ausgehend(UDP, [169, 254, 169, 254], port));
    }
    assert!(
        r.ausgehend(TCP, [169, 254, 169, 253], 80),
        "/32: nur diese Adresse"
    );
    assert!(
        !r.ausgehend(TCP, [10, 200, 0, 1], 22),
        "das ganze Netz 10.0.0.0/8"
    );
    assert!(r.ausgehend(TCP, [11, 0, 0, 1], 22));
    assert_eq!(
        r.sperren()[1],
        Sperre::Ziel {
            netz: [10, 0, 0, 0],
            praefix: 8
        },
        "die Bits hinter dem Präfix fallen weg"
    );
    assert_eq!(
        satz(&["sperre ziel 10.0.0.0/8"]).sperren(),
        &r.sperren()[1..]
    );
}

#[test]
fn die_loopback_ist_nie_gesperrt() {
    let r = satz(&[
        "sperre ziel 0.0.0.0/0",
        "sperre tcp 80",
        "sperre ziel 127.0.0.1",
    ]);
    assert!(
        !r.ausgehend(UDP, [1, 1, 1, 1], 53),
        "/0 sperrt alles andere"
    );
    assert!(r.ausgehend(TCP, LOOPBACK, 80));
    assert!(r.ausgehend(UDP, [127, 0, 0, 53], 53));
}

#[test]
fn entsperre_hebt_genau_eine_sperre_auf() {
    let mut r = satz(&["sperre 25", "sperre ziel 192.0.2.0/24"]);
    assert_eq!(r.befehl("entsperre tcp 25").unwrap(), "entsperre tcp 25");
    assert!(r.ausgehend(TCP, [8, 8, 8, 8], 25));
    assert!(!r.ausgehend(TCP, [192, 0, 2, 7], 25));
    r.befehl("entsperre ziel 192.0.2.99/24").unwrap();
    assert!(r.sperren().is_empty() && r.ausgehend(TCP, [192, 0, 2, 7], 25));
    assert!(
        r.befehl("entsperre udp 9").is_ok(),
        "eine fehlende Sperre aufheben ändert nichts"
    );
}

#[test]
fn ein_gesperrtes_ziel_ist_auch_fuer_ping_gesperrt_ein_port_nicht() {
    let r = satz(&["sperre ziel 169.254.169.254", "sperre tcp 25"]);
    assert!(!r.ausgehend(ICMP, [169, 254, 169, 254], 0));
    assert!(r.ausgehend(ICMP, [8, 8, 8, 8], 0));
}
