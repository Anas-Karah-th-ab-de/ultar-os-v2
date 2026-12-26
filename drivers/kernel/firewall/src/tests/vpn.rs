//! Die VPN-Sperre: was an einem Tunnel vorbei darf.

use crate::vpn::{Vpn, Weg};
use crate::*;

const SERVER: Ip = Ip::V4([198, 51, 100, 7]);

fn v(z: &str) -> Vpn {
    Vpn::lesen(z).unwrap_or_else(|e| panic!("{z}: {e:?}"))
}

fn darf(s: &str, weg: Weg, proto: u8, an: &str, port: u16) -> bool {
    v(s).erlaubt(weg, proto, (Ip::parse(an).unwrap(), port), 0)
}

/// Der Dienst sucht den Server unter seinem Namen neu, während die Sperre gilt.
#[test]
fn eine_frage_des_dienstes_geht_hinaus_und_keine_andere() {
    let nur = v("nur 198.51.100.7 51820");
    let mit = nur.nach("frage 9.9.9.9 40123").unwrap();
    let darf = |s: &Vpn, weg, proto, an: &str, port, von| s.erlaubt(weg, proto, (Ip::parse(an).unwrap(), port), von);
    for weg in [Weg::Nah, Weg::Fern] {
        assert!(darf(&mit, weg, UDP, "9.9.9.9", 53, 40123));
        assert!(!darf(&mit, weg, UDP, "9.9.9.9", 53, 40124), "die Frage eines anderen Programms");
        assert!(!darf(&mit, weg, UDP, "9.9.9.9", 53, 0));
        assert!(!darf(&mit, weg, UDP, "1.1.1.1", 53, 40123), "ein anderer Namensserver");
        assert!(!darf(&mit, weg, TCP, "9.9.9.9", 53, 40123) && !darf(&mit, Weg::Fern, UDP, "9.9.9.9", 443, 40123));
        assert!(darf(&mit, weg, UDP, "198.51.100.7", 51820, 5), "der Server bleibt");
    }
    // der Weg dorthin fuehrt um den Tunnel herum, solange gefragt wird
    let an = |s: &Vpn, ip: &str| s.vorbei(Ip::parse(ip).unwrap());
    assert!(an(&mit, "9.9.9.9") && an(&mit, "198.51.100.7") && !an(&mit, "1.1.1.1") && !an(&nur, "9.9.9.9"));
    assert!(mit.umwege() && !v("dns").umwege() && v("dns").nach("frage 9.9.9.9 1").unwrap().umwege());
    // sie endet mit ihrem Befehl und mit jedem anderen, und aendert sonst nichts
    assert_eq!(mit.nach("frage aus").unwrap(), nur);
    assert_eq!(mit.nach("nur 198.51.100.7 51820").unwrap(), nur);
    assert_eq!((mit.text(), mit.sperrt(), mit.server()), (nur.text(), true, Some(SERVER)));
    for z in ["frage", "frage 9.9.9.9", "frage 9.9.9.9 0", "frage 127.0.0.1 5", "frage aus jetzt", "frage 9.9.9.9 5 6 7"] {
        assert!(nur.nach(z).is_err(), "{z}");
    }
    assert!(Vpn::lesen("frage 9.9.9.9 40123").is_err(), "kein Stand fuer sich");
}

#[test]
fn am_tunnel_vorbei_geht_nur_der_tunnel_selbst() {
    let nur = "nur 198.51.100.7 51820";
    assert!(darf(nur, Weg::Tunnel, TCP, "93.184.216.34", 443));
    assert!(!darf(nur, Weg::Fern, TCP, "93.184.216.34", 443));
    assert!(!darf(nur, Weg::Fern, UDP, "9.9.9.9", 53));
    assert!(!darf(nur, Weg::Fern, ICMP, "9.9.9.9", 0));
    assert!(!darf(nur, Weg::Fern, TCP, "2606:4700::1111", 443), "IPv6 ist kein Umweg");
    assert!(darf(nur, Weg::Fern, UDP, "198.51.100.7", 51820));
    assert!(!darf(nur, Weg::Fern, TCP, "198.51.100.7", 51820), "nur sein Protokoll");
    assert!(!darf(nur, Weg::Fern, UDP, "198.51.100.7", 53), "nur sein Port");
}

#[test]
fn ein_server_mit_ipv6_adresse() {
    let nur = "nur 2001:db8::7 51820";
    assert!(darf(nur, Weg::Fern, UDP, "2001:db8::7", 51820));
    assert!(!darf(nur, Weg::Fern, TCP, "2001:db8::7", 51820), "nur sein Protokoll");
    assert!(!darf(nur, Weg::Fern, UDP, "2001:db8::8", 51820), "nur seine Adresse");
    assert!(!darf(nur, Weg::Fern, UDP, "198.51.100.7", 51820));
    assert!(darf(nur, Weg::Tunnel, TCP, "2606:4700::1111", 443), "IPv6 im Tunnel");
    assert!(darf(nur, Weg::Nah, TCP, "fe80::20", 631) && !darf(nur, Weg::Fern, TCP, "2606:4700::1111", 443));
    assert_eq!(v(nur).server(), Ip::parse("2001:db8::7"));
}

#[test]
fn das_eigene_netz_bleibt_ohne_namensfragen() {
    for s in ["nur 198.51.100.7 51820", "nur 192.168.1.2 51820"] {
        assert!(darf(s, Weg::Nah, TCP, "192.168.1.20", 631), "Drucker");
        assert!(darf(s, Weg::Nah, UDP, "224.0.0.251", 5353));
        assert!(!darf(s, Weg::Nah, UDP, "192.168.1.1", 53), "der Router erfaehrt keine Namen");
        assert!(!darf(s, Weg::Nah, TCP, "192.168.1.1", 853));
        assert!(!darf(s, Weg::Nah, UDP, "fe80::1", 53));
    }
    // der Tunnel nennt keinen Namensserver: der des eigenen Netzes, aber keiner dahinter
    let namen = "nur 198.51.100.7 51820 namen";
    assert!(darf(namen, Weg::Nah, UDP, "192.168.1.1", 53) && !darf(namen, Weg::Fern, UDP, "9.9.9.9", 53));
}

#[test]
fn waehrend_der_name_gesucht_wird_gehen_nur_namensfragen() {
    assert!(darf("dns", Weg::Nah, UDP, "192.168.1.1", 53) && darf("dns", Weg::Fern, UDP, "9.9.9.9", 53));
    assert!(!darf("dns", Weg::Fern, TCP, "93.184.216.34", 443));
    assert!(darf("dns", Weg::Nah, TCP, "192.168.1.20", 631));
}

#[test]
fn vor_dem_ersten_wort_des_netzdienstes_geht_nichts_hinaus() {
    assert!(Vpn::START.sperrt() && Vpn::START.server().is_none() && v("start") == Vpn::START);
    assert!(!darf("start", Weg::Fern, TCP, "93.184.216.34", 443));
    assert!(!darf("start", Weg::Fern, UDP, "9.9.9.9", 53));
    assert!(!darf("start", Weg::Nah, UDP, "192.168.1.1", 53));
    // auch nicht zum Server: noch nennt ihn niemand
    assert!(!darf("start", Weg::Fern, UDP, "198.51.100.7", 51820));
    assert!(darf("start", Weg::Nah, TCP, "192.168.1.20", 22), "das eigene Netz bleibt");
}

#[test]
fn ohne_sperre_ist_alles_erlaubt_und_der_server_bekannt() {
    for s in ["aus", "weg 198.51.100.7 51820"] {
        assert!(!v(s).sperrt() && darf(s, Weg::Fern, TCP, "93.184.216.34", 443));
    }
    assert_eq!((v("aus").server(), v("weg 198.51.100.7 1").server()), (None, Some(SERVER)));
    assert_eq!(Vpn::AUS, v("aus"));
}

#[test]
fn zeilen() {
    for z in [
        "aus",
        "start",
        "dns",
        "weg 198.51.100.7 51820",
        "nur 198.51.100.7 51820",
        "nur 198.51.100.7 51820 namen",
        "weg 2001:db8::7 51820",
        "nur fd12:3::1 51820 namen",
    ] {
        assert_eq!(v(z).text(), z);
    }
    for z in ["", "an", "nur", "nur 198.51.100.7", "nur 198.51.100.7 0", "nur 198.51.100.7 70000", "nur 127.0.0.1 5",
              "nur 0.0.0.0 5", "nur 255.255.255.255 5", "nur a 5", "aus jetzt", "nur ::1 5",
              "nur :: 5", "nur ff02::1 5", "nur fe80::1 5", "nur ::ffff:198.51.100.7 5", "nur 2001:db8::7 0"] {
        assert!(Vpn::lesen(z).is_err(), "{z}");
    }
}
