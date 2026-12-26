//! Die VPN-Sperre: solange ein VPN alles tragen soll, geht nichts daran vorbei – auch nicht, wenn der
//! Tunnel abbricht, sein Dienst neu startet oder das Netz wechselt (OFFEN-PLAN 8.5).
//!
//! Der Netzdienst schreibt die Stufe nach `/sys/kernel/ultar/vpn`:
//!
//! | Befehl | Wirkung |
//! |---|---|
//! | `aus` | keine Sperre, kein Umweg |
//! | `start` | Sperre; es ist noch nichts entschieden: nur das eigene Netz, keine Namensfrage |
//! | `weg <ip> <port>` | keine Sperre; Pakete zum VPN-Server gehen nie in den Tunnel |
//! | `dns` | Sperre; nur Namensfragen dürfen hinaus (der Name des Servers wird gerade aufgelöst) |
//! | `nur <ip> <port> [namen]` | Sperre; nur der Tunnel und die Pakete zum VPN-Server (UDP) dürfen hinaus |
//! | `frage <ip> <port>`, `frage aus` | sonst bleibt alles, wie es ist; dazu darf dieser eine eigene Port (UDP) den Namensserver `<ip>` fragen |
//!
//! `frage` ist für den Dienst selbst: Antwortet der VPN-Server nicht mehr, sucht er dessen Namen neu. Mit `dns` ginge dabei
//! jede Namensfrage des Geräts am Tunnel vorbei. Jeder andere Befehl beendet sie.
//!
//! Das eigene Netz (Drucker, andere Geräte) bleibt unter beiden Sperren erreichbar, wie bei einem Tunnel ohne
//! Sperre auch – aber **keine Namensfrage** dorthin: sie nennt dem Router, wohin der Mensch geht. Nur mit
//! `namen` (die Einstellung des Tunnels nennt keinen eigenen Namensserver) bleibt auch sie erlaubt; sonst fände
//! kein Programm mehr eine Adresse.
//!
//! `start` gilt nach dem Einschalten, wenn die Sperre beim Ausschalten an war ([`Vpn::START`]; der
//! Kern merkt sich das in der Firmware): bis der Netzdienst gesprochen hat, käme sonst jeder früher
//! gestartete Dienst am Tunnel vorbei.

use crate::{Fehler, Ip, UDP};
use ultar_ip6::addr;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Ports, über die Namen gefragt werden (DNS, DNS über TLS).
const NAMEN: [u16; 2] = [53, 853];

/// Wie streng die Sperre ist.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stufe {
    /// keine
    #[default]
    Aus,
    /// alles zu: der Netzdienst hat seit dem Einschalten noch nichts gesagt
    Start,
    /// nur Namensfragen
    Dns,
    /// nur der Tunnel und sein Server
    Nur,
}

/// Wohin ein Paket ginge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weg {
    /// in den Tunnel
    Tunnel,
    /// ins Netz, in dem das Gerät selbst ist (ohne Router), auch Rundruf und Gruppen dort
    Nah,
    /// über einen Router hinaus
    Fern,
}

/// Stand der Sperre.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Vpn {
    stufe: Stufe,
    server: Option<(Ip, u16)>,
    /// Namensfragen ins eigene Netz sind erlaubt
    namen: bool,
    /// Namensserver und eigener Port der einen Frage, die dazu hinaus darf
    frage: Option<(Ip, u16)>,
}

/// Ob ein VPN-Server diese Adresse haben kann: eine einzelne Maschine, nicht das Gerät selbst und
/// nicht nur am eigenen Kabel (dort nennt erst die Karte dazu die Adresse ganz).
fn ziel(ip: &Ip) -> bool {
    match *ip {
        Ip::V4(a) => !matches!(a[0], 0 | 127 | 224..=255),
        Ip::V6(a) => {
            let einzeln = !addr::is_multicast(a) && !addr::is_link_local(a);
            einzeln && a[0] != 0 && matches!(Ip::from_mapped(a), Ip::V6(_))
        }
    }
}

impl Vpn {
    /// Keine Sperre.
    pub const AUS: Vpn = Vpn { stufe: Stufe::Aus, server: None, namen: false, frage: None };
    /// Alles zu, bis der Netzdienst spricht.
    pub const START: Vpn = Vpn { stufe: Stufe::Start, server: None, namen: false, frage: None };

    /// Der Stand nach dem Befehl `zeile`. Bei `Err` gilt weiter, was galt.
    pub fn nach(&self, zeile: &str) -> Result<Vpn, Fehler> {
        match zeile.trim().strip_prefix("frage ").map(str::trim) {
            Some("aus") => Ok(Vpn { frage: None, ..*self }),
            // (Adresse und Port wie die eines Servers)
            Some(wer) => Ok(Vpn { frage: Vpn::lesen(&format!("weg {wer}"))?.server, ..*self }),
            None => Vpn::lesen(zeile),
        }
    }

    /// Liest einen Befehl, der alles festlegt. Bei `Err` gilt weiter, was galt.
    pub fn lesen(zeile: &str) -> Result<Vpn, Fehler> {
        let w: Vec<&str> = zeile.split_whitespace().collect();
        let server = |ip: &str, port: &str| {
            let ip = Ip::parse(ip).filter(ziel).ok_or(Fehler::Ziel)?;
            let port = port.parse().ok().filter(|p| *p != 0).ok_or(Fehler::Port)?;
            Ok(Some((ip, port)))
        };
        let (stufe, server) = match w.as_slice() {
            ["aus"] => (Stufe::Aus, None),
            ["start"] => (Stufe::Start, None),
            ["dns"] => (Stufe::Dns, None),
            ["weg", ip, port] => (Stufe::Aus, server(ip, port)?),
            ["nur", ip, port] | ["nur", ip, port, "namen"] => (Stufe::Nur, server(ip, port)?),
            _ => return Err(Fehler::Unbekannt),
        };
        Ok(Vpn { stufe, server, namen: w.len() == 4, frage: None })
    }

    /// Ob es etwas zu prüfen gibt.
    pub fn sperrt(&self) -> bool {
        self.stufe != Stufe::Aus
    }

    /// Die Adresse des VPN-Servers.
    pub fn server(&self) -> Option<Ip> {
        self.server.map(|s| s.0)
    }

    /// Ob es Adressen gibt, zu denen kein Weg durch den Tunnel führt.
    pub fn umwege(&self) -> bool {
        self.server.is_some() || self.frage.is_some()
    }

    /// Ob Pakete an `ip` nie in den Tunnel gehen: an seinen Server, und an den Namensserver, der nach ihm gefragt wird.
    pub fn vorbei(&self, ip: Ip) -> bool {
        [self.server, self.frage].into_iter().flatten().any(|(a, _)| a == ip)
    }

    /// Darf ein Paket hinaus? `von`: der eigene Port, wo es einen gibt. (Die Loopback fragt nicht.)
    pub fn erlaubt(&self, weg: Weg, proto: u8, (an, port): (Ip, u16), von: u16) -> bool {
        let name = NAMEN.contains(&port);
        match (self.stufe, weg) {
            (Stufe::Aus, _) | (_, Weg::Tunnel) => true,
            _ if proto == UDP && self.server == Some((an, port)) => true,
            _ if proto == UDP && port == NAMEN[0] && self.frage == Some((an, von)) => true,
            (Stufe::Dns, _) if name => true,
            (_, Weg::Nah) => !name || self.namen,
            (_, Weg::Fern) => false,
        }
    }

    /// Der Stand als Zeile (so liest [`Vpn::lesen`] sie wieder).
    pub fn text(&self) -> String {
        match (self.stufe, self.server) {
            (Stufe::Start, _) => String::from("start"),
            (Stufe::Dns, _) => String::from("dns"),
            (s, Some((ip, port))) => {
                let wort = if s == Stufe::Nur { "nur" } else { "weg" };
                format!("{wort} {ip} {port}{}", if self.namen { " namen" } else { "" })
            }
            (_, None) => String::from("aus"),
        }
    }
}
