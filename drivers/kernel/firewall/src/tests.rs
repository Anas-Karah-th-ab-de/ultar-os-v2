//! Die Regeln, wie der Kern sie für jedes Paket fragt (`kernel/ultar-kern/src/firewall.rs`).

use super::*;

const FREMD: [u8; 4] = [10, 79, 0, 1];
const GERAET: [u8; 4] = [10, 0, 2, 15];
pub(super) const LOOPBACK: [u8; 4] = [127, 0, 0, 1];
const ROOT: Ziel = Ziel::Dienst { nutzer: 0 };

pub(super) fn satz(zeilen: &[&str]) -> Regeln {
    let mut r = Regeln::new();
    for z in zeilen {
        r.befehl(z).unwrap_or_else(|e| panic!("{z}: {e:?}"));
    }
    r
}

fn dienst(nutzer: u32) -> Ziel {
    Ziel::Dienst { nutzer }
}

mod karten;
mod aus;
mod ipv6;
mod kopf;
mod vpn;

#[test]
fn ohne_regel_ist_eingehend_alles_zu() {
    let mut r = Regeln::new();
    for port in [1, 22, 80, 443, 8080, 47810, 65535] {
        assert!(!r.eingehend(TCP, FREMD, port, ROOT), "tcp {port}");
        assert!(!r.eingehend(UDP, FREMD, port, dienst(1000)), "udp {port}");
        assert!(
            !r.eingehend(TCP, FREMD, port, Ziel::Niemand),
            "tcp {port} ohne Dienst"
        );
    }
    assert!(!r.ping());
    assert_eq!(r.text(), "standard: alles zu\nping aus\n");
    let text = r.text();
    assert_eq!(r.befehl("").unwrap(), text, "leere Zeile zeigt den Satz");
}

#[test]
fn offen_oeffnet_genau_einen_port_eines_protokolls() {
    let r = satz(&["offen 22", "offen udp 5353", "offen tcp 8080"]);
    assert!(r.eingehend(TCP, FREMD, 22, ROOT));
    assert!(!r.eingehend(UDP, FREMD, 22, ROOT), "offen 22 ist nur TCP");
    assert!(r.eingehend(UDP, FREMD, 5353, dienst(7)));
    assert!(
        !r.eingehend(TCP, FREMD, 5353, dienst(7)),
        "offen udp ist nur UDP"
    );
    assert!(r.eingehend(TCP, FREMD, 8080, ROOT));
    assert!(
        !r.eingehend(TCP, FREMD, 23, ROOT) && !r.eingehend(TCP, FREMD, 21, ROOT),
        "Nachbarports bleiben zu"
    );
    assert!(
        !r.eingehend(TCP, FREMD, 22, Ziel::Niemand),
        "ein offener Port ohne Dienst nimmt nichts an"
    );
    assert_eq!(r.offene().len(), 3);
}

#[test]
fn offen_fuer_einen_nutzer_gilt_nur_fuer_dessen_sockets() {
    let r = satz(&["offen 47810 nutzer 833", "offen udp 47810 nutzer 833"]);
    for proto in [TCP, UDP] {
        assert!(r.eingehend(proto, FREMD, 47810, dienst(833)));
        assert!(!r.eingehend(proto, FREMD, 47810, ROOT), "auch root nicht");
        assert!(
            !r.eingehend(proto, FREMD, 47810, dienst(1000)),
            "kein anderes Programm auf dem Port"
        );
        assert!(
            !r.eingehend(proto, FREMD, 47810, Ziel::Niemand),
            "der Dienst lauscht nicht: zu"
        );
    }
    assert!(
        !r.eingehend(TCP, FREMD, 47811, dienst(833)),
        "nur dieser Port"
    );
}

#[test]
fn eine_spaetere_regel_desselben_ports_ersetzt_die_fruehere() {
    let mut r = satz(&["offen 22", "offen 22 nutzer 5"]);
    assert_eq!(
        r.offene(),
        &[Offen {
            proto: TCP,
            port: 22,
            nutzer: Some(5)
        }]
    );
    assert!(!r.eingehend(TCP, FREMD, 22, ROOT));
    r.befehl("offen tcp 22").unwrap();
    assert_eq!(r.offene().len(), 1);
    assert!(r.eingehend(TCP, FREMD, 22, ROOT));
}

#[test]
fn zu_schliesst_den_port_ganz() {
    let mut r = satz(&["offen 22 nutzer 5", "offen udp 22", "offen udp 53"]);
    assert_eq!(r.befehl("zu 22").unwrap(), "zu tcp 22");
    assert!(!r.eingehend(TCP, FREMD, 22, dienst(5)));
    assert!(r.eingehend(UDP, FREMD, 22, ROOT), "zu 22 ist nur TCP");
    r.befehl("zu udp 53").unwrap();
    assert!(!r.eingehend(UDP, FREMD, 53, ROOT));
    r.befehl("zu udp 9999").unwrap();
    assert_eq!(
        r.offene().len(),
        1,
        "einen geschlossenen Port schließen ändert nichts"
    );
}

#[test]
fn antworten_auf_eigene_verbindungen_duerfen_immer_herein() {
    let r = Regeln::new();
    for port in [1, 53, 443, 40000, 65535] {
        assert!(r.eingehend(TCP, FREMD, port, Ziel::Antwort));
        assert!(r.eingehend(UDP, [8, 8, 8, 8], port, Ziel::Antwort));
    }
}

#[test]
fn die_loopback_ist_immer_offen() {
    let r = Regeln::new();
    assert!(r.eingehend(TCP, LOOPBACK, 22, Ziel::Niemand));
    assert!(r.eingehend(UDP, [127, 255, 255, 254], 9, ROOT));
}

#[test]
fn ein_rahmen_von_der_karte_mit_loopback_adresse_ist_gefaelscht() {
    assert!(von_karte_gueltig(FREMD, GERAET));
    assert!(
        !von_karte_gueltig(LOOPBACK, GERAET),
        "Absender 127.0.0.1 von außen"
    );
    assert!(!von_karte_gueltig([127, 9, 9, 9], GERAET));
    assert!(
        !von_karte_gueltig(FREMD, LOOPBACK),
        "Empfänger 127.0.0.1 von außen"
    );
    assert!(
        von_karte_gueltig([128, 0, 0, 1], [126, 255, 255, 255]),
        "nur 127.0.0.0/8"
    );
}

#[test]
fn grenzen_der_ports() {
    let mut r = Regeln::new();
    assert_eq!(r.befehl("offen 1").unwrap(), "offen tcp 1");
    assert_eq!(r.befehl("offen udp 65535").unwrap(), "offen udp 65535");
    for falsch in [
        "offen 0",
        "offen 65536",
        "offen 99999",
        "offen -1",
        "offen +22",
        "offen 2 2",
        "offen 0x16",
        "offen 000022",
        "offen 22.0",
        "offen",
        "offen tcp",
        "zu 0",
        "sperre 0",
        "sperre udp 70000",
    ] {
        assert_eq!(
            r.befehl(falsch).map(|_| ()),
            Err(if falsch == "offen 2 2" {
                Fehler::Unbekannt
            } else {
                Fehler::Port
            }),
            "{falsch}"
        );
    }
    assert_eq!(
        r.offene().len(),
        2,
        "keine falsche Zeile hat etwas geöffnet"
    );
    assert!(r.eingehend(TCP, FREMD, 1, ROOT) && r.eingehend(UDP, FREMD, 65535, ROOT));
}

#[test]
fn zu_viele_offene_ports() {
    let mut r = Regeln::new();
    for port in 1..=MAX_OFFEN as u16 {
        r.befehl(&format!("offen {port}")).unwrap();
    }
    assert_eq!(r.befehl("offen 1000"), Err(Fehler::ZuVieleOffen));
    assert!(!r.eingehend(TCP, FREMD, 1000, ROOT));
    assert!(
        r.befehl("offen 5 nutzer 9").is_ok(),
        "ein offener Port lässt sich auch voll noch ändern"
    );
    r.befehl("zu 1").unwrap();
    assert!(r.befehl("offen 1000").is_ok(), "nach zu ist wieder Platz");
    assert_eq!(r.offene().len(), MAX_OFFEN);
}

#[test]
fn fehlformen_in_der_regeldatei_aendern_nichts() {
    let datei = "# Kopf\n\
                 \n\
                 offen 22   # SSH\n\
                 offen\n\
                 offen icmp 5\n\
                 OFFEN 80\n\
                 offen 81 nutzer\n\
                 offen 82 nutzer x\n\
                 offen 83 nutzer 4294967295\n\
                 offen 84 extra\n\
                 ping vielleicht\n\
                 sperre ziel 300.1.1.1\n\
                 sperre ziel 10.0.0.0/33\n\
                 sperre ziel 1.2.3\n\
                 sperre ziel 1.2.3.4.5\n\
                 sperre ziel\n\
                 zu 22 jetzt\n\
                 irgendwas\n\
                 \toffen\tudp\t53\t\n";
    let mut r = Regeln::new();
    let fehler = r.laden(datei);
    let erwartet = [
        (4, Fehler::Port),
        (5, Fehler::Port),
        (6, Fehler::Unbekannt),
        (7, Fehler::Nutzer),
        (8, Fehler::Nutzer),
        (9, Fehler::Nutzer),
        (10, Fehler::Unbekannt),
        (11, Fehler::Unbekannt),
        (12, Fehler::Ziel),
        (13, Fehler::Ziel),
        (14, Fehler::Ziel),
        (15, Fehler::Ziel),
        (16, Fehler::Ziel),
        (17, Fehler::Unbekannt),
        (18, Fehler::Unbekannt),
    ];
    assert_eq!(fehler, erwartet);
    assert_eq!(
        r,
        satz(&["offen 22", "offen udp 53"]),
        "nur die guten Zeilen gelten"
    );
    assert!(r.sperren().is_empty() && !r.ping());
    for f in erwartet.map(|(_, f)| f) {
        assert!(!f.text().is_empty());
    }
}

#[test]
fn ping_an_und_aus() {
    let mut r = satz(&["ping an"]);
    assert!(r.ping());
    assert_eq!(r.befehl("ping vielleicht"), Err(Fehler::Unbekannt));
    assert!(r.ping(), "eine falsche Zeile ändert nichts");
    r.befehl("ping aus").unwrap();
    assert!(!r.ping());
}

#[test]
fn der_text_liest_sich_als_derselbe_satz() {
    let r = satz(&[
        "offen 22",
        "offen udp 47810 nutzer 833",
        "sperre 25",
        "sperre ziel 169.254.169.254",
        "sperre ziel 10.0.0.0/8",
        "ping an",
    ]);
    let text = r.text();
    let mut zeilen = text.lines();
    assert_eq!(zeilen.next(), Some("standard: alles zu"));
    let rest: Vec<&str> = zeilen.collect();
    assert_eq!(
        rest,
        [
            "offen tcp 22",
            "offen udp 47810 nutzer 833",
            "sperre tcp 25",
            "sperre ziel 169.254.169.254",
            "sperre ziel 10.0.0.0/8",
            "ping an"
        ]
    );
    assert_eq!(satz(&rest), r);
}

/// Wert `key = <zahl>` einer TOML-Zeile ohne Einrückung.
fn toml_zahl(text: &str, key: &str) -> Option<u32> {
    text.lines().find_map(|z| {
        z.strip_prefix(key)?
            .trim_start()
            .strip_prefix('=')?
            .trim()
            .parse()
            .ok()
    })
}

#[test]
fn der_alte_verbund_nur_fuer_seinen_dienst() {
    let uid = toml_zahl(include_str!("../../../../rootfs/etc/ultar/ids.toml"), "verbund");
    assert_eq!(uid, Some(VERBUND_NUTZER), "ids.toml");
    let datei = include_str!("../../../../rootfs/etc/ultar/services/verbund.toml");
    assert_eq!(toml_zahl(datei, "user"), Some(VERBUND_NUTZER), "verbund.toml");
    for (proto, port) in [(UDP, VERBUND_UDP), (TCP, VERBUND_TCP)] {
        assert!(verbund_offen(proto, port, dienst(VERBUND_NUTZER)));
        for ziel in [ROOT, dienst(833), Ziel::Niemand, Ziel::Antwort] {
            assert!(!verbund_offen(proto, port, ziel), "{ziel:?}");
        }
    }
    // die Ports gelten je Protokoll, sonst keiner
    assert!(!verbund_offen(TCP, VERBUND_UDP, dienst(VERBUND_NUTZER)));
    assert!(!verbund_offen(UDP, VERBUND_TCP, dienst(VERBUND_NUTZER)));
    assert!(!verbund_offen(TCP, 22, dienst(VERBUND_NUTZER)));
}

#[test]
fn die_ausgelieferte_regeldatei() {
    let mut r = Regeln::new();
    assert_eq!(
        r.laden(include_str!("../../../../rootfs/etc/ultar/firewall")),
        []
    );
    // der Geräteverbund (ultar-mesh, Port 47810) nur für seinen eigenen Benutzer
    let mesh = toml_zahl(
        include_str!("../../../../rootfs/etc/ultar/services/mesh.toml"),
        "user",
    )
    .expect("mesh.toml: user");
    for proto in [TCP, UDP] {
        assert!(r.eingehend(proto, FREMD, 47810, dienst(mesh)));
        assert!(!r.eingehend(proto, FREMD, 47810, ROOT));
        assert!(
            !r.eingehend(proto, FREMD, 47810, Ziel::Niemand),
            "Verbund aus: zu"
        );
    }
    // der Druckdienst (ultar-printd): nur UDP 5353 (mDNS-Antworten der Druckersuche) und nur f??r seinen Benutzer
    let printd = toml_zahl(
        include_str!("../../../../rootfs/etc/ultar/services/printd.toml"),
        "user",
    )
    .expect("printd.toml: user");
    assert!(r.eingehend(UDP, FREMD, 5353, dienst(printd)));
    assert!(!r.eingehend(UDP, FREMD, 5353, ROOT));
    assert!(!r.eingehend(UDP, FREMD, 5353, dienst(mesh)));
    assert!(
        !r.eingehend(TCP, FREMD, 5353, dienst(printd)),
        "mDNS nur UDP"
    );
    assert_eq!(r.offene().len(), 3, "sonst ist nichts offen");
    assert!(r.offene().iter().all(|o| o.nutzer == Some(mesh)
        || (o.nutzer == Some(printd) && o.proto == UDP && o.port == 5353)));
    assert!(!r.ping());
    // ausgehend: nur der Metadienst der Cloud-Anbieter gesperrt, alles, was das System braucht, frei
    assert!(!r.ausgehend(TCP, [169, 254, 169, 254], 80));
    for (proto, an, port) in [
        (UDP, [255, 255, 255, 255], 67),
        (UDP, [10, 0, 2, 3], 53),
        (TCP, [93, 184, 216, 34], 443),
        (UDP, [255, 255, 255, 255], 47810),
        (TCP, [192, 168, 1, 20], 47810),
        (UDP, [129, 6, 15, 28], 123),
    ] {
        assert!(r.ausgehend(proto, an, port), "{an:?}:{port}");
    }
}
