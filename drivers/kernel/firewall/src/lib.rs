//! # ultar-firewall – die Brandmauer des Ultar-Kerns als reine Logik
//!
//! **Bereich:** Kernteil (reine Logik). Der Kern (`kernel/ultar-kern/src/firewall.rs`) hält einen
//! [`Regeln`]-Satz und fragt ihn für jedes Paket; hier wird dieselbe Logik auf dem Rechner geprüft.
//!
//! * **Eingehend: standardmäßig alles zu.** Eine neue Verbindung oder ein Datagramm von fremder
//!   Adresse erreicht einen lauschenden Dienst nur, wenn `offen [tcp|udp] <port> [nutzer <uid>]` den
//!   Port öffnet – mit `nutzer` nur für Sockets dieses Benutzers. So ist der Port des Geräteverbunds
//!   nur erreichbar, solange dessen Dienst selbst lauscht: ausgeschaltet, abgestürzt oder ein anderes
//!   Programm auf dem Port – zu, ohne dass der Dienst die Brandmauer verwalten dürfte.
//!   Antworten auf eigene Verbindungen ([`Ziel::Antwort`]) und die Loopback dürfen immer herein; ein
//!   Rahmen von einer Netzkarte, der sich als Loopback ausgibt, nie ([`von_karte_gueltig`]).
//! * **Ausgehend: standardmäßig erlaubt**, einzelne Ziele gesperrt: `sperre [tcp|udp] <port>` (an
//!   jeden Empfänger), `sperre ziel <a.b.c.d>[/<präfix>]` (jedes Protokoll, jeder Port). Die Loopback
//!   ist nie gesperrt. Was eine Zelle erreichen darf, regelt ihr eigenes Netzrecht, nicht dieser Satz.
//! * **Je Karte und je Benutzer** ([`karte`]): `karte <name> zu` schließt eine Karte für alles Ungefragte,
//!   `nutzer <uid> nur <name>[,…]|aus` hält einen Benutzer (eine App) auf bestimmten Karten.
//! * `ping an|aus`: Antwort auf Ping.
//! * `ipv6 an|aus`: IPv6 überhaupt. Ohne die Zeile ist es aus: kein Socket, keine Adresse, kein Rahmen.
//!
//! **IPv6.** Jede Regel gilt für beide Familien. Zu Hause steht zwischen dem Internet und einem offenen
//! IPv4-Port meist noch der Router (NAT); eine IPv6-Adresse ist dagegen weltweit erreichbar. Darum öffnet
//! `offen` einen Port über IPv6 nur für Absender aus dem **eigenen Netz** ([`Regeln::eingehend6`]). Eine
//! Sperre eines IPv4-Ziels trifft auch die IPv6-Adressen, die zu ihm führen (NAT64, 6to4); `sperre ziel
//! 0.0.0.0/0` sperrt alles, auch IPv6.
//!
//! Eine Zeile, die nicht genau einer Regel entspricht, ändert nichts ([`Fehler`]): ein Tippfehler
//! öffnet nie einen Port.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub mod karte;
mod kopf;
pub mod vpn;
mod zeile;
use karte::{Karte, Karten, Netze};
pub use kopf::{ipv4, Kopf};
use ultar_ip6::addr::{self, V6};
pub use ultar_ip6::Ip;
use zeile::proto_name;
pub use zeile::{lesen, offen_zeile, sperre_zeile};

/// Protokollnummer von ICMP (nur Sperren eines Ziels treffen es, es hat keine Ports).
pub const ICMP: u8 = 1;
/// Protokollnummer von TCP.
pub const TCP: u8 = 6;
/// Protokollnummer von UDP.
pub const UDP: u8 = 17;
/// Höchstens so viele geöffnete Ports.
pub const MAX_OFFEN: usize = 64;
/// Höchstens so viele ausgehende Sperren.
pub const MAX_SPERREN: usize = 64;

/// Ein geöffneter Port.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Offen {
    /// [`TCP`] oder [`UDP`]
    pub proto: u8,
    /// lokaler Port (1–65535)
    pub port: u16,
    /// nur für Sockets dieses Benutzers (`None`: für jeden)
    pub nutzer: Option<u32>,
}

/// Eine ausgehende Sperre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sperre {
    /// alles an diesen entfernten Port, gleich an wen
    Port {
        /// [`TCP`] oder [`UDP`]
        proto: u8,
        /// entfernter Port (1–65535)
        port: u16,
    },
    /// alles an diese Adresse oder dieses Netz
    Ziel {
        /// Netzadresse (die Bits hinter dem Präfix sind 0)
        netz: [u8; 4],
        /// Präfixlänge 0–32
        praefix: u8,
    },
    /// alles an diese IPv6-Adresse oder dieses IPv6-Netz
    Ziel6 {
        /// Netzadresse (die Bits hinter dem Präfix sind 0)
        netz: V6,
        /// Präfixlänge 0–128
        praefix: u8,
    },
}

impl Sperre {
    fn trifft(&self, proto: u8, an: Ip, port: u16) -> bool {
        // die IPv4-Adresse, die gemeint ist – auch hinter einer Übersetzung (NAT64) oder einem Tunnel
        let v4 = match an {
            Ip::V4(a) => Some(a),
            Ip::V6(a) => addr::embedded_v4(a),
        };
        match (*self, an) {
            (Sperre::Port { proto: p, port: q }, _) => p == proto && q == port,
            (Sperre::Ziel { praefix: 0, .. }, _) => true,
            (Sperre::Ziel { netz, praefix }, _) => {
                v4.is_some_and(|a| u32::from_be_bytes(a) & maske(praefix) == u32::from_be_bytes(netz))
            }
            (Sperre::Ziel6 { netz, praefix }, Ip::V6(a)) => {
                addr::same_prefix(addr::unzoned(a), netz, praefix)
            }
            (Sperre::Ziel6 { .. }, Ip::V4(_)) => false,
        }
    }
}

/// Eine Zeile der Regeldatei oder von `/proc/ultar/firewall`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Befehl {
    /// `offen [tcp|udp] <port> [nutzer <uid>]` (ersetzt eine Regel desselben Ports)
    Offen(Offen),
    /// `zu [tcp|udp] <port>`: der Port ist wieder ganz zu (auch für einen Benutzer)
    Zu {
        /// [`TCP`] oder [`UDP`]
        proto: u8,
        /// lokaler Port
        port: u16,
    },
    /// `sperre …`
    Sperre(Sperre),
    /// `entsperre …`
    Entsperre(Sperre),
    /// `karte <name> zu|offen`
    Karte {
        /// welche
        karte: Karte,
        /// für alles Ungefragte geschlossen
        zu: bool,
    },
    /// `nutzer <uid> nur <name>[,<name>…]`, `aus` (keine Karte) oder `frei` (`None`: jede)
    Nutzer {
        /// Benutzerkennung
        uid: u32,
        /// seine Karten
        netze: Option<Netze>,
    },
    /// `ping an|aus`
    Ping(bool),
    /// `ipv6 an|aus`
    Ipv6(bool),
    /// leere Zeile: den Satz zeigen
    Zeigen,
}

/// Warum eine Zeile nichts geändert hat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fehler {
    /// kein Port 1–65535
    Port,
    /// keine Benutzerkennung nach `nutzer`
    Nutzer,
    /// keine Adresse oder kein Präfix (IPv4 0–32, IPv6 0–128)
    Ziel,
    /// schon [`MAX_OFFEN`] Ports offen
    ZuVieleOffen,
    /// schon [`MAX_SPERREN`] Sperren
    ZuVieleSperren,
    /// kein Name einer Netzkarte
    Karte,
    /// schon [`karte::MAX_KARTEN`] geschlossene Karten oder [`karte::MAX_NUTZER`] Benutzer mit einer Regel
    ZuVieleKarten,
    /// keine Regel
    Unbekannt,
}

impl Fehler {
    /// Meldung für Konsole und Protokoll.
    pub fn text(self) -> &'static str {
        match self {
            Fehler::Port => "Port? (1-65535)",
            Fehler::Nutzer => "Benutzer? (nutzer <uid>)",
            Fehler::Ziel => "Ziel? (a.b.c.d[/0-32] oder IPv6-Adresse[/0-128])",
            Fehler::ZuVieleOffen => "zu viele offene Ports (hoechstens 64)",
            Fehler::ZuVieleSperren => "zu viele Sperren (hoechstens 64)",
            Fehler::Karte => "Karte? (Name wie eth0 oder wlan0, hoechstens 8 je Benutzer)",
            Fehler::ZuVieleKarten => "zu viele Regeln je Karte (16) oder je Benutzer (256)",
            Fehler::Unbekannt => "offen [tcp|udp] <port> [nutzer <uid>] | zu [tcp|udp] <port> | sperre|entsperre [tcp|udp] <port> | sperre|entsperre ziel <adresse>[/n] | karte <name> zu|offen | nutzer <uid> nur <name>[,<name>]|aus|frei | ping an|aus | ipv6 an|aus",
        }
    }
}

/// Was ein eingehendes Paket auf diesem Gerät erreicht.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ziel {
    /// eine eigene Verbindung: bestehende TCP-Verbindung, UDP-Gegenstelle, an die gesendet wurde
    Antwort,
    /// einen lauschenden Socket (TCP) oder einen gebundenen (UDP) dieses Benutzers
    Dienst {
        /// effektive Benutzerkennung dessen, der den Socket anlegte
        nutzer: u32,
    },
    /// nichts
    Niemand,
}

/// Port der Meldungen des alten Verbunds (`ultar-verbund` v1, UDP).
pub const VERBUND_UDP: u16 = 47800;
/// Port seines Kanals (TCP).
pub const VERBUND_TCP: u16 = 47801;
/// Benutzer seines Dienstes (`/etc/ultar/ids.toml`, `verbund`).
pub const VERBUND_NUTZER: u32 = 852;

/// Ist der alte Verbund **eingeschaltet**: lässt er dieses Paket herein? Nur an seine zwei Ports und nur zu
/// einem Socket seines Dienstes – ein anderes Programm, das den Port belegt, bleibt von außen unsichtbar
/// (wie `offen <port> nutzer <uid>`). Wer den Dienst zum Prüfen unter anderer Kennung startet, öffnet die Ports
/// dafür ausdrücklich mit einer Regel.
pub fn verbund_offen(proto: u8, port: u16, ziel: Ziel) -> bool {
    matches!((proto, port), (UDP, VERBUND_UDP) | (TCP, VERBUND_TCP)) && ziel == Ziel::Dienst { nutzer: VERBUND_NUTZER }
}

/// Darf ein Rahmen, der über eine Netzkarte kam, überhaupt angesehen werden? Nie einer, der von der
/// Loopback `127.0.0.0/8` zu kommen oder an sie zu gehen behauptet: das ist gefälscht (er träfe sonst
/// Dienste und Verbindungen, die nur das Gerät selbst sieht). Auch keiner mit einem Absender, den es
/// nicht gibt: `0.0.0.0/8` (steht im Socket für „noch keine Gegenstelle“), eine Gruppe, der Rundruf
/// oder der reservierte Bereich. Der DHCP-Client liest seine Rahmen vorher.
pub fn von_karte_gueltig(quelle: [u8; 4], ziel: [u8; 4]) -> bool {
    !matches!(quelle[0], 0 | 127 | 224..=255) && ziel[0] != 127
}

/// Nimmt ein Socket, der an die Adresse `gebunden` gebunden ist, ein Paket an `ziel`? Ein an die
/// Loopback gebundener nur, was an die Loopback ging: ein geöffneter Port macht ihn nicht von außen
/// erreichbar.
pub fn gebunden_fuer(gebunden: [u8; 4], ziel: [u8; 4]) -> bool {
    gebunden[0] != 127 || ziel[0] == 127
}

/// [`von_karte_gueltig`] für IPv6: nie `::1`, `::`, eine Gruppe oder eine abgebildete IPv4-Adresse als
/// Absender, nie `::1` oder `::` als Empfänger. (Die Suche nach Doppelten kommt von `::`; sie geht an die
/// Nachbarsuche, nie an einen Socket.)
pub fn von_karte_gueltig6(quelle: V6, ziel: V6) -> bool {
    let niemand = |a: V6| a == addr::ANY || a == addr::LOOPBACK;
    let v4 = quelle[..10] == [0; 10] && matches!(quelle[10..12], [0, 0] | [0xff, 0xff]);
    !niemand(quelle) && !niemand(ziel) && !addr::is_multicast(quelle) && !v4
}

/// [`gebunden_fuer`] für einen IPv6-Socket: `::` nimmt alles, jede andere Adresse nur, was an sie ging.
pub fn gebunden_fuer6(gebunden: V6, ziel: V6) -> bool {
    gebunden == addr::ANY || gebunden == ziel
}

pub(crate) fn maske(praefix: u8) -> u32 {
    if praefix == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(praefix.min(32)))
    }
}

/// Der Regelsatz der Brandmauer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Regeln {
    offen: Vec<Offen>,
    sperren: Vec<Sperre>,
    karten: Karten,
    ping: bool,
    ipv6: bool,
}

impl Regeln {
    /// Alles zu, nichts gesperrt, kein Ping.
    pub const fn new() -> Self {
        Self {
            offen: Vec::new(),
            sperren: Vec::new(),
            karten: Karten::new(),
            ping: false,
            ipv6: false,
        }
    }

    /// Eine Zeile lesen und anwenden; `Ok`: was jetzt gilt.
    pub fn befehl(&mut self, zeile: &str) -> Result<String, Fehler> {
        let befehl = lesen(zeile)?;
        self.anwenden(befehl)
    }

    /// Einen Befehl anwenden; bei `Err` bleibt der Satz, wie er war.
    pub fn anwenden(&mut self, befehl: Befehl) -> Result<String, Fehler> {
        match befehl {
            Befehl::Offen(o) => {
                if let Some(alt) = self
                    .offen
                    .iter_mut()
                    .find(|x| x.proto == o.proto && x.port == o.port)
                {
                    *alt = o;
                } else if self.offen.len() >= MAX_OFFEN {
                    return Err(Fehler::ZuVieleOffen);
                } else {
                    self.offen.push(o);
                }
                Ok(offen_zeile(&o))
            }
            Befehl::Zu { proto, port } => {
                self.offen.retain(|x| !(x.proto == proto && x.port == port));
                Ok(format!("zu {} {port}", proto_name(proto)))
            }
            Befehl::Sperre(s) => {
                if !self.sperren.contains(&s) {
                    if self.sperren.len() >= MAX_SPERREN {
                        return Err(Fehler::ZuVieleSperren);
                    }
                    self.sperren.push(s);
                }
                Ok(sperre_zeile(&s))
            }
            Befehl::Entsperre(s) => {
                self.sperren.retain(|x| *x != s);
                Ok(format!("ent{}", sperre_zeile(&s)))
            }
            Befehl::Karte { karte, zu } => {
                self.karten.schliessen(karte, zu)?;
                Ok(karte::karte_zeile(&karte, zu))
            }
            Befehl::Nutzer { uid, netze } => {
                let zeile = karte::nutzer_zeile(uid, netze.as_deref());
                self.karten.setzen(uid, netze)?;
                Ok(zeile)
            }
            Befehl::Ping(an) => {
                self.ping = an;
                Ok(String::from(if an { "ping an" } else { "ping aus" }))
            }
            Befehl::Ipv6(an) => {
                self.ipv6 = an;
                Ok(String::from(if an { "ipv6 an" } else { "ipv6 aus" }))
            }
            Befehl::Zeigen => Ok(self.text()),
        }
    }

    /// Eine Regeldatei anwenden (eine Regel je Zeile, `#` leitet einen Kommentar ein). Eine Zeile
    /// mit Fehler wird übergangen; zurück kommen ihre Nummer (ab 1) und der Fehler.
    pub fn laden(&mut self, datei: &str) -> Vec<(usize, Fehler)> {
        let mut fehler = Vec::new();
        for (i, zeile) in datei.lines().enumerate() {
            let zeile = zeile.split('#').next().unwrap_or("").trim();
            if zeile.is_empty() {
                continue;
            }
            if let Err(e) = self.befehl(zeile) {
                fehler.push((i + 1, e));
            }
        }
        fehler
    }

    /// Darf ein eingehendes Paket von `von` an den lokalen `port` herein? Ein Rahmen von einer
    /// Netzkarte hat [`von_karte_gueltig`] schon bestanden: `127.0.0.0/8` ist hier die Loopback.
    pub fn eingehend(&self, proto: u8, von: [u8; 4], port: u16, ziel: Ziel) -> bool {
        if von[0] == 127 {
            return true;
        }
        match ziel {
            Ziel::Antwort => true,
            Ziel::Niemand => false,
            Ziel::Dienst { nutzer } => self.offen.iter().any(|o| {
                o.proto == proto && o.port == port && o.nutzer.is_none_or(|n| n == nutzer)
            }),
        }
    }

    /// [`Regeln::eingehend`] für IPv6. `nah`: `von` ist im eigenen Netz (am selben Kabel oder privat);
    /// aus dem Internet kommt über IPv6 nur die Antwort auf eigene Verbindungen herein.
    pub fn eingehend6(&self, proto: u8, von: V6, nah: bool, port: u16, ziel: Ziel) -> bool {
        if von == addr::LOOPBACK {
            return true;
        }
        match ziel {
            Ziel::Antwort => true,
            // ab hier entscheidet dieselbe Regel wie für IPv4
            _ => nah && self.eingehend(proto, [0; 4], port, ziel),
        }
    }

    /// Darf ein Programm an `an`:`port` senden bzw. sich dorthin verbinden?
    pub fn ausgehend(&self, proto: u8, an: impl Into<Ip>, port: u16) -> bool {
        let an = an.into();
        an.is_loopback() || !self.sperren.iter().any(|s| s.trifft(proto, an, port))
    }

    /// Antwort auf Ping?
    pub fn ping(&self) -> bool {
        self.ping
    }

    /// IPv6 eingeschaltet?
    pub fn ipv6(&self) -> bool {
        self.ipv6
    }

    /// Die geöffneten Ports.
    pub fn offene(&self) -> &[Offen] {
        &self.offen
    }

    /// Die ausgehenden Sperren.
    pub fn sperren(&self) -> &[Sperre] {
        &self.sperren
    }

    /// Die Regeln je Karte und je Benutzer.
    pub fn karten(&self) -> &Karten {
        &self.karten
    }

    /// Der Satz als Text: `standard: alles zu`, je Regel eine Zeile, die [`lesen`] wieder liest,
    /// zuletzt `ping an|aus`.
    pub fn text(&self) -> String {
        let mut s = String::from("standard: alles zu\n");
        for o in &self.offen {
            s += &offen_zeile(o);
            s.push('\n');
        }
        for x in &self.sperren {
            s += &sperre_zeile(x);
            s.push('\n');
        }
        s += &self.karten.text();
        s += if self.ping { "ping an\n" } else { "ping aus\n" };
        if self.ipv6 {
            s += "ipv6 an\n";
        }
        s
    }
}

#[cfg(test)]
mod tests;
