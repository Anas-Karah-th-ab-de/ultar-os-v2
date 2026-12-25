//! Eine Zeile der Regeldatei lesen und eine Regel wieder als Zeile schreiben.

use crate::karte::{liste, Karte, Netze, Nimmt};
use crate::{maske, Befehl, Fehler, Offen, Sperre, TCP, UDP};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_ip6::addr::masked;
use ultar_ip6::{parse_v6, Ip};

/// nur Ziffern, höchstens `stellen` (kein Vorzeichen, kein Leerraum)
fn zahl(s: &str, stellen: usize) -> Option<u64> {
    (!s.is_empty() && s.len() <= stellen && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn port(s: &str) -> Result<u16, Fehler> {
    zahl(s, 5)
        .filter(|p| (1..=65535).contains(p))
        .map(|p| p as u16)
        .ok_or(Fehler::Port)
}

fn nutzer(s: &str) -> Result<u32, Fehler> {
    // u32::MAX ist „keine Kennung“ (-1)
    zahl(s, 10)
        .filter(|u| *u < u64::from(u32::MAX))
        .map(|u| u as u32)
        .ok_or(Fehler::Nutzer)
}

/// `<IPv6-Adresse>[/<präfix>]`
fn netz6(s: &str) -> Result<Sperre, Fehler> {
    let (adresse, praefix) = match s.split_once('/') {
        Some((a, p)) => (a, zahl(p, 3).filter(|p| *p <= 128).ok_or(Fehler::Ziel)? as u8),
        None => (s, 128),
    };
    let a = parse_v6(adresse).ok_or(Fehler::Ziel)?;
    // eine abgebildete IPv4-Adresse ist für den Kern die IPv4-Adresse: die Regel träfe nie
    if matches!(Ip::from_mapped(a), Ip::V4(_)) {
        return Err(Fehler::Ziel);
    }
    Ok(Sperre::Ziel6 {
        netz: masked(a, praefix),
        praefix,
    })
}

fn netz(s: &str) -> Result<Sperre, Fehler> {
    if s.contains(':') {
        return netz6(s);
    }
    let (adresse, praefix) = match s.split_once('/') {
        Some((a, p)) => (
            a,
            zahl(p, 2).filter(|p| *p <= 32).ok_or(Fehler::Ziel)? as u8,
        ),
        None => (s, 32),
    };
    let mut ip = [0u8; 4];
    let mut teile = adresse.split('.');
    for b in ip.iter_mut() {
        *b = teile
            .next()
            .and_then(|t| zahl(t, 3))
            .filter(|v| *v <= 255)
            .ok_or(Fehler::Ziel)? as u8;
    }
    if teile.next().is_some() {
        return Err(Fehler::Ziel);
    }
    let netz = (u32::from_be_bytes(ip) & maske(praefix)).to_be_bytes();
    Ok(Sperre::Ziel { netz, praefix })
}

/// `[tcp|udp] <port>` am Anfang von `w` (ohne Angabe TCP) und was danach kommt.
fn proto_port<'a>(w: &'a [&'a str]) -> Result<(u8, u16, &'a [&'a str]), Fehler> {
    match w {
        ["tcp", p, rest @ ..] => Ok((TCP, port(p)?, rest)),
        ["udp", p, rest @ ..] => Ok((UDP, port(p)?, rest)),
        [p, rest @ ..] => Ok((TCP, port(p)?, rest)),
        [] => Err(Fehler::Port),
    }
}

fn sperre(w: &[&str]) -> Result<Sperre, Fehler> {
    match w {
        ["ziel", n] => netz(n),
        ["ziel", ..] => Err(Fehler::Ziel),
        _ => match proto_port(w)? {
            (proto, port, []) => Ok(Sperre::Port { proto, port }),
            _ => Err(Fehler::Unbekannt),
        },
    }
}

/// `karte <name> …`
fn karte(name: &str, wie: &[&str]) -> Result<Befehl, Fehler> {
    let was = match wie {
        ["zu"] => Some(true),
        ["offen"] => Some(false),
        ["nimmt", ..] => None,
        _ => return Err(Fehler::Unbekannt),
    };
    let karte = Karte::neu(name).ok_or(Fehler::Karte)?;
    if let Some(zu) = was {
        return Ok(Befehl::Karte { karte, zu });
    }
    if let ["nimmt", "nichts"] = wie {
        return Ok(Befehl::NimmtNichts(karte));
    }
    let (proto, port, rest) = proto_port(&wie[1..])?;
    let ["nutzer", u] = rest else {
        return Err(Fehler::Nutzer);
    };
    let nutzer = nutzer(u)?;
    Ok(Befehl::Nimmt(Nimmt { karte, proto, port, nutzer }))
}

/// Eine Zeile lesen (ohne Kommentar; Wörter durch Leerraum getrennt, klein geschrieben).
pub fn lesen(zeile: &str) -> Result<Befehl, Fehler> {
    let w: Vec<&str> = zeile.split_whitespace().collect();
    match w.as_slice() {
        [] => Ok(Befehl::Zeigen),
        ["ping", "an"] => Ok(Befehl::Ping(true)),
        ["ping", "aus"] => Ok(Befehl::Ping(false)),
        ["ipv6", "an"] => Ok(Befehl::Ipv6(true)),
        ["ipv6", "aus"] => Ok(Befehl::Ipv6(false)),
        ["offen", rest @ ..] => {
            let (proto, port, rest) = proto_port(rest)?;
            let nutzer = match rest {
                [] => None,
                ["nutzer", u] => Some(nutzer(u)?),
                ["nutzer", ..] => return Err(Fehler::Nutzer),
                _ => return Err(Fehler::Unbekannt),
            };
            Ok(Befehl::Offen(Offen {
                proto,
                port,
                nutzer,
            }))
        }
        ["zu", rest @ ..] => match proto_port(rest)? {
            (proto, port, []) => Ok(Befehl::Zu { proto, port }),
            _ => Err(Fehler::Unbekannt),
        },
        ["karte", name, wie @ ..] => karte(name, wie),
        ["nutzer", uid, rest @ ..] => {
            let netze = match rest {
                ["frei"] => None,
                ["aus"] => Some(Netze::new()),
                ["nur", namen] => Some(liste(namen)?),
                _ => return Err(Fehler::Unbekannt),
            };
            let uid = nutzer(uid)?;
            Ok(Befehl::Nutzer { uid, netze })
        }
        ["sperre", rest @ ..] => Ok(Befehl::Sperre(sperre(rest)?)),
        ["entsperre", rest @ ..] => Ok(Befehl::Entsperre(sperre(rest)?)),
        _ => Err(Fehler::Unbekannt),
    }
}

pub(crate) fn proto_name(p: u8) -> &'static str {
    if p == TCP {
        "tcp"
    } else {
        "udp"
    }
}

/// Die Zeile, die eine Öffnung beschreibt (so liest [`lesen`] sie wieder).
pub fn offen_zeile(o: &Offen) -> String {
    match o.nutzer {
        Some(n) => format!("offen {} {} nutzer {n}", proto_name(o.proto), o.port),
        None => format!("offen {} {}", proto_name(o.proto), o.port),
    }
}

/// Die Zeile, die eine Sperre beschreibt (so liest [`lesen`] sie wieder).
pub fn sperre_zeile(s: &Sperre) -> String {
    match *s {
        Sperre::Port { proto, port } => format!("sperre {} {port}", proto_name(proto)),
        Sperre::Ziel {
            netz: [a, b, c, d],
            praefix: 32,
        } => format!("sperre ziel {a}.{b}.{c}.{d}"),
        Sperre::Ziel {
            netz: [a, b, c, d],
            praefix,
        } => format!("sperre ziel {a}.{b}.{c}.{d}/{praefix}"),
        Sperre::Ziel6 { netz, praefix: 128 } => format!("sperre ziel {}", Ip::V6(netz)),
        Sperre::Ziel6 { netz, praefix } => format!("sperre ziel {}/{praefix}", Ip::V6(netz)),
    }
}
