//! IPv6: dieselben Regeln, eingehend nur aus dem eigenen Netz.

use super::satz;
use crate::*;

fn a(s: &str) -> [u8; 16] {
    ultar_ip6::parse_v6(s).unwrap()
}

fn an(s: &str) -> Ip {
    Ip::V6(a(s))
}

const ROOT: Ziel = Ziel::Dienst { nutzer: 0 };

#[test]
fn ohne_die_zeile_ist_ipv6_aus() {
    assert!(!Regeln::new().ipv6());
    let r = satz(&["ipv6 an"]);
    assert!(r.ipv6() && r.text().ends_with("ping aus\nipv6 an\n"));
    assert!(!satz(&["ipv6 an", "ipv6 aus"]).ipv6());
    assert!(matches!(lesen("ipv6"), Err(Fehler::Unbekannt)));
}

#[test]
fn ein_offener_port_ist_aus_dem_internet_trotzdem_zu() {
    let r = satz(&["offen 22", "offen 47810 nutzer 833"]);
    let (fremd, nachbar) = (a("2606:4700::1"), a("2001:db8:1:2::9"));
    assert!(!r.eingehend6(TCP, fremd, false, 22, ROOT));
    assert!(r.eingehend6(TCP, nachbar, true, 22, ROOT));
    assert!(!r.eingehend6(TCP, nachbar, true, 23, ROOT));
    assert!(!r.eingehend6(UDP, nachbar, true, 22, ROOT));
    assert!(!r.eingehend6(TCP, nachbar, true, 47810, ROOT), "nur für seinen Benutzer");
    assert!(r.eingehend6(TCP, nachbar, true, 47810, Ziel::Dienst { nutzer: 833 }));
    assert!(!r.eingehend6(TCP, nachbar, true, 22, Ziel::Niemand));
    assert!(r.eingehend6(TCP, fremd, false, 50000, Ziel::Antwort));
    assert!(r.eingehend6(TCP, a("::1"), false, 1, ROOT), "die Loopback");
}

#[test]
fn eine_sperre_gilt_auch_auf_umwegen() {
    let r = satz(&["sperre 25", "sperre ziel 169.254.169.254", "sperre ziel 2001:db8:5::1/48"]);
    assert!(!r.ausgehend(TCP, an("2606::1"), 25));
    assert!(r.ausgehend(TCP, an("2606::1"), 443));
    for s in ["64:ff9b::169.254.169.254", "2002:a9fe:a9fe::1", "::169.254.169.254"] {
        assert!(!r.ausgehend(TCP, an(s), 80), "{s}");
    }
    assert!(!r.ausgehend(UDP, an("2001:db8:5:1::7"), 53));
    assert!(r.ausgehend(UDP, an("2001:db8:6::7"), 53));
    assert!(r.text().contains("sperre ziel 2001:db8:5::/48\n"));
    let alles = satz(&["sperre ziel 0.0.0.0/0"]);
    assert!(!alles.ausgehend(TCP, an("2606::1"), 443) && alles.ausgehend(TCP, an("::1"), 443));
    let nur6 = satz(&["sperre ziel ::/0"]);
    assert!(!nur6.ausgehend(TCP, an("2606::1"), 443) && nur6.ausgehend(TCP, [8, 8, 8, 8], 443));
}

#[test]
fn zeilen_lesen_und_schreiben() {
    for z in ["sperre ziel 2001:db8::/32", "sperre ziel fd00::1"] {
        let r = satz(&[z]);
        assert!(r.text().contains(&format!("{z}\n")), "{}", r.text());
        let mut s = r.clone();
        s.befehl(&format!("ent{z}")).unwrap();
        assert!(s.sperren().is_empty());
    }
    for z in ["::/129", "::ffff:1.2.3.4", "2001:db8::/", "2001:db8::1%2", "1:2/64", "::/-1"] {
        assert_eq!(lesen(&format!("sperre ziel {z}")), Err(Fehler::Ziel), "{z}");
    }
}

#[test]
fn wer_kein_absender_sein_kann() {
    let ich = a("2001:db8::5");
    assert!(von_karte_gueltig6(a("2606::1"), ich) && von_karte_gueltig6(a("fe80::1"), ich));
    for s in ["::", "::1", "ff02::1", "::ffff:127.0.0.1", "::127.0.0.1"] {
        assert!(!von_karte_gueltig6(a(s), ich), "{s}");
    }
    assert!(!von_karte_gueltig6(a("2606::1"), a("::1")) && !von_karte_gueltig6(a("2606::1"), a("::")));
    assert!(gebunden_fuer6(a("::"), ich) && gebunden_fuer6(ich, ich) && !gebunden_fuer6(a("::1"), ich));
}
