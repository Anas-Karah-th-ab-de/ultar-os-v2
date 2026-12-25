//! Regeln je Netzkarte und je Benutzer.

use super::satz;
use crate::karte::{MAX_JE_NUTZER, MAX_KARTEN, MAX_NIMMT, MAX_NUTZER};
use crate::*;

fn netze(r: &Regeln, uid: u32) -> Option<Vec<&str>> {
    let n = r.karten().nutzer().find(|n| n.0 == uid)?.1;
    Some(n.iter().map(|k| k.name()).collect())
}

#[test]
fn eine_karte_geht_zu_und_wieder_auf() {
    let mut r = satz(&["offen 22", "karte wlan0 zu", "karte wlan0 zu"]);
    assert!(r.karten().zu("wlan0") && !r.karten().zu("wlan1") && !r.karten().zu("wlan"));
    assert_eq!(r.text().matches("karte ").count(), 1);
    assert_eq!(r.befehl("karte wlan0 offen"), Ok("karte wlan0 offen".into()));
    assert!(!r.karten().zu("wlan0"));
    assert_eq!(r.befehl("karte wlan0 offen"), Ok("karte wlan0 offen".into()), "schon offen");
}

#[test]
fn ein_benutzer_hat_nur_seine_karten() {
    let mut r = satz(&["nutzer 20003 nur eth0,wlan0,eth0", "nutzer 20004 aus"]);
    assert_eq!(netze(&r, 20003), Some(vec!["eth0", "wlan0"]));
    assert_eq!(netze(&r, 20004), Some(vec![]));
    assert_eq!(netze(&r, 20005), None, "keine Regel");
    r.befehl("nutzer 20003 nur eth1").unwrap();
    assert_eq!(netze(&r, 20003), Some(vec!["eth1"]), "die spaetere gilt");
    r.befehl("nutzer 20003 frei").unwrap();
    r.befehl("nutzer 20003 frei").unwrap();
    assert_eq!((netze(&r, 20003), netze(&r, 20004)), (None, Some(vec![])));
}

#[test]
fn ein_port_ist_nur_auf_einer_karte_offen() {
    let mut r = satz(&["karte eth1 nimmt udp 67 nutzer 826", "karte eth1 nimmt 53 nutzer 826", "karte eth2 nimmt udp 67 nutzer 826"]);
    let auf = |r: &Regeln| r.karten().nimmt().iter().map(|n| (n.karte.name().to_string(), n.proto, n.port, n.nutzer)).collect::<Vec<_>>();
    let eth1 = |proto, port, nutzer| ("eth1".to_string(), proto, port, nutzer);
    let eth2 = ("eth2".to_string(), UDP, 67, 826);
    assert_eq!(auf(&r), [eth1(UDP, 67, 826), eth1(TCP, 53, 826), eth2.clone()]);
    // auf den anderen Karten ist der Port so zu wie vorher
    assert!(!r.eingehend(UDP, [10, 42, 0, 9], 67, Ziel::Dienst { nutzer: 826 }));
    assert!(r.offene().is_empty() && !r.karten().zu("eth1"));
    r.befehl("karte eth1 nimmt udp 67 nutzer 900").unwrap();
    assert_eq!(auf(&r)[0], eth1(UDP, 67, 900), "derselbe Port: der spaetere Benutzer");
    assert_eq!(r.befehl("karte eth1 nimmt nichts"), Ok("karte eth1 nimmt nichts".into()));
    assert_eq!(auf(&r), [eth2]);
    assert!(r.befehl("karte eth9 nimmt nichts").is_ok(), "nichts zu nehmen ist kein Fehler");
}

#[test]
fn der_text_liest_sich_wieder() {
    let r = satz(&["karte wlan0 zu", "karte eth1 nimmt udp 53 nutzer 826", "karte eth1 nimmt tcp 53 nutzer 826", "karte eth1 zu", "nutzer 20003 nur eth0,wlan0", "nutzer 20004 aus", "ping an"]);
    let mut wieder = Regeln::new();
    let text = r.text();
    let ohne_kopf = text.strip_prefix("standard: alles zu\n").unwrap();
    assert_eq!(wieder.laden(ohne_kopf), vec![]);
    assert_eq!(wieder, r, "{text}");
}

#[test]
fn ein_tippfehler_aendert_nichts_und_die_zahl_ist_begrenzt() {
    let mut r = satz(&["karte wlan0 zu", "nutzer 20003 nur eth0"]);
    let vorher = r.clone();
    for z in [
        "karte", "karte wlan0", "karte wlan0 auf", "karte WLAN0 zu", "karte 0eth zu", "karte ../x zu",
        "karte abcdefghijklmnop zu", "karte wlan0 nimmt", "karte wlan0 nimmt 53", "karte wlan0 nimmt udp 53 nutzer",
        "karte wlan0 nimmt udp 0 nutzer 826", "karte wlan0 nimmt udp 53 nutzer -1", "karte wlan0 nimmt alles",
        "karte wlan0 nimmt udp 53 nutzer 826 x", "karte wlan0 zu nimmt nichts", "karte W nimmt nichts", "nutzer", "nutzer 20003", "nutzer 20003 nur", "nutzer 20003 nur eth0,",
        "nutzer 20003 nur eth0 wlan0", "nutzer -1 aus", "nutzer 4294967295 aus", "nutzer x frei", "nutzer 20003 an",
    ] {
        assert!(r.befehl(z).is_err(), "{z}");
        assert_eq!(r, vorher, "{z}");
    }
    let viele: Vec<String> = (0..=MAX_JE_NUTZER).map(|i| format!("eth{i}")).collect();
    assert_eq!(r.befehl(&format!("nutzer 5 nur {}", viele.join(","))), Err(Fehler::Karte));
    for i in 1..MAX_KARTEN {
        r.befehl(&format!("karte eth{i} zu")).unwrap();
    }
    assert_eq!(r.befehl("karte eth99 zu"), Err(Fehler::ZuVieleKarten));
    for port in 1..=MAX_NIMMT {
        r.befehl(&format!("karte eth1 nimmt {port} nutzer 826")).unwrap();
    }
    assert_eq!(r.befehl("karte eth1 nimmt 99 nutzer 826"), Err(Fehler::ZuVieleKarten));
    assert!(r.befehl("karte eth1 nimmt 1 nutzer 827").is_ok(), "ein vorhandener laesst sich aendern");
    for i in 1..MAX_NUTZER {
        r.befehl(&format!("nutzer {i} aus")).unwrap();
    }
    assert_eq!(r.befehl("nutzer 9999 aus"), Err(Fehler::ZuVieleKarten));
    assert!(r.befehl("nutzer 20003 aus").is_ok(), "eine vorhandene laesst sich aendern");
}
