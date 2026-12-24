//! Regeln je Netzkarte und je Benutzer.

use super::satz;
use crate::karte::{MAX_JE_NUTZER, MAX_KARTEN, MAX_NUTZER};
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
fn der_text_liest_sich_wieder() {
    let r = satz(&["karte wlan0 zu", "karte eth1 zu", "nutzer 20003 nur eth0,wlan0", "nutzer 20004 aus", "ping an"]);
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
        "karte abcdefghijklmnop zu", "nutzer", "nutzer 20003", "nutzer 20003 nur", "nutzer 20003 nur eth0,",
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
    for i in 1..MAX_NUTZER {
        r.befehl(&format!("nutzer {i} aus")).unwrap();
    }
    assert_eq!(r.befehl("nutzer 9999 aus"), Err(Fehler::ZuVieleKarten));
    assert!(r.befehl("nutzer 20003 aus").is_ok(), "eine vorhandene laesst sich aendern");
}
