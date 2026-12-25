//! Regeln je Netzkarte und je Benutzer (OFFEN-PLAN 8.2b, N5 und N6).
//!
//! * `karte <name> zu`: über diese Karte kommt nichts ungefragt herein, auch kein geöffneter Port und
//!   kein Ping – das Netz dahinter ist ein fremdes (Café, Hotel). Antworten auf eigene Verbindungen
//!   kommen. `karte <name> offen` nimmt es zurück.
//! * `karte <name> nimmt [tcp|udp] <port> nutzer <uid>` (OFFEN-PLAN 8.1): dieser Port ist nur auf dieser
//!   Karte offen und nur für einen Socket dieses Benutzers, auch wenn die Karte sonst zu ist: hinter ihr
//!   sind die Gäste eines Hotspots, und das ist, was sie von diesem Gerät brauchen (Adresse, Namen).
//!   `karte <name> nimmt nichts` nimmt alle zurück.
//! * `nutzer <uid> nur <name>[,<name>…]`: was dieser Benutzer sendet, geht nur über diese Karten
//!   hinaus; `nutzer <uid> aus`: über keine; `nutzer <uid> frei`: wieder über jede. Jede App hat ihren
//!   eigenen Benutzer, so gilt die Regel für eine App. Die Loopback bleibt.
//!
//! Die Regeln nennen Karten beim Namen: eine Karte, die erst später kommt, ist bei `zu` gleich zu, und
//! bei `nur` nicht erlaubt.

use crate::zeile::proto_name;
use crate::Fehler;
use alloc::string::String;
use alloc::vec::Vec;

/// Höchstens so viele geschlossene Karten.
pub const MAX_KARTEN: usize = 16;
/// Höchstens so viele Benutzer mit einer Regel.
pub const MAX_NUTZER: usize = 256;
/// Höchstens so viele Karten in einer Regel.
pub const MAX_JE_NUTZER: usize = 8;
/// Höchstens so viele Ports, die nur auf einer Karte offen sind.
pub const MAX_NIMMT: usize = 32;

/// Name einer Netzkarte: 1–15 Kleinbuchstaben, Ziffern und `-`, vorn ein Buchstabe.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Karte {
    name: [u8; 15],
    len: u8,
}

impl Karte {
    /// Der Name, wenn es einer sein kann.
    pub fn neu(name: &str) -> Option<Karte> {
        let gut = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        let b = name.as_bytes();
        let ok = (1..=15).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|b| gut(*b));
        let mut k = Karte { name: [0; 15], len: b.len() as u8 };
        ok.then(|| {
            k.name[..b.len()].copy_from_slice(b);
            k
        })
    }

    /// Als Text.
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..usize::from(self.len)]).unwrap_or("")
    }
}

/// Welche Karten ein Benutzer hat (leer: keine).
pub type Netze = Vec<Karte>;

/// `<name>[,<name>…]`, keiner doppelt.
pub(crate) fn liste(s: &str) -> Result<Netze, Fehler> {
    let mut v = Netze::new();
    for n in s.split(',') {
        let k = Karte::neu(n).ok_or(Fehler::Karte)?;
        if !v.contains(&k) {
            v.push(k);
        }
    }
    (v.len() <= MAX_JE_NUTZER).then_some(v).ok_or(Fehler::Karte)
}

/// Ein Port, der nur auf einer Karte offen ist und nur für einen Socket eines Benutzers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nimmt {
    /// auf welcher
    pub karte: Karte,
    /// [`crate::TCP`] oder [`crate::UDP`]
    pub proto: u8,
    /// lokaler Port
    pub port: u16,
    /// wessen Socket
    pub nutzer: u32,
}

/// Die Regeln je Karte und je Benutzer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Karten {
    zu: Vec<Karte>,
    nimmt: Vec<Nimmt>,
    nutzer: Vec<(u32, Netze)>,
}

impl Karten {
    pub(crate) const fn new() -> Self {
        Self { zu: Vec::new(), nimmt: Vec::new(), nutzer: Vec::new() }
    }

    pub(crate) fn schliessen(&mut self, k: Karte, zu: bool) -> Result<(), Fehler> {
        let da = self.zu.contains(&k);
        if zu && !da {
            if self.zu.len() >= MAX_KARTEN {
                return Err(Fehler::ZuVieleKarten);
            }
            self.zu.push(k);
        } else if !zu {
            self.zu.retain(|x| *x != k);
        }
        Ok(())
    }

    /// Ein Port mehr auf einer Karte (derselbe Port für einen anderen Benutzer: dessen gilt jetzt).
    pub(crate) fn nehmen(&mut self, n: Nimmt) -> Result<(), Fehler> {
        let derselbe = |x: &Nimmt| x.karte == n.karte && x.proto == n.proto && x.port == n.port;
        match self.nimmt.iter().position(derselbe) {
            Some(i) => self.nimmt[i] = n,
            None if self.nimmt.len() >= MAX_NIMMT => return Err(Fehler::ZuVieleKarten),
            None => self.nimmt.push(n),
        }
        Ok(())
    }

    /// Auf `k` ist kein Port mehr eigens offen.
    pub(crate) fn nichts_nehmen(&mut self, k: Karte) {
        self.nimmt.retain(|n| n.karte != k);
    }

    /// `netze`: `None` heißt frei.
    pub(crate) fn setzen(&mut self, uid: u32, netze: Option<Netze>) -> Result<(), Fehler> {
        let da = self.nutzer.iter().position(|n| n.0 == uid);
        match (da, netze) {
            (Some(i), Some(n)) => self.nutzer[i].1 = n,
            (Some(i), None) => drop(self.nutzer.swap_remove(i)),
            (None, Some(_)) if self.nutzer.len() >= MAX_NUTZER => return Err(Fehler::ZuVieleKarten),
            (None, Some(n)) => self.nutzer.push((uid, n)),
            (None, None) => {}
        }
        Ok(())
    }

    /// Ob die Karte `name` für alles Ungefragte zu ist.
    pub fn zu(&self, name: &str) -> bool {
        self.zu.iter().any(|k| k.name() == name)
    }

    /// Die Ports, die nur auf einer Karte offen sind.
    pub fn nimmt(&self) -> &[Nimmt] {
        &self.nimmt
    }

    /// Die Benutzer mit einer Regel und ihre Karten.
    pub fn nutzer(&self) -> impl Iterator<Item = (u32, &[Karte])> + '_ {
        self.nutzer.iter().map(|(u, n)| (*u, n.as_slice()))
    }

    /// Je Regel eine Zeile, wie [`crate::lesen`] sie wieder liest.
    pub(crate) fn text(&self) -> String {
        let mut s = String::new();
        for k in &self.zu {
            s += &karte_zeile(k, true);
            s.push('\n');
        }
        for n in &self.nimmt {
            s += &nimmt_zeile(n);
            s.push('\n');
        }
        for (u, n) in &self.nutzer {
            s += &nutzer_zeile(*u, Some(n));
            s.push('\n');
        }
        s
    }
}

pub(crate) fn karte_zeile(k: &Karte, zu: bool) -> String {
    alloc::format!("karte {} {}", k.name(), if zu { "zu" } else { "offen" })
}

pub(crate) fn nimmt_zeile(n: &Nimmt) -> String {
    let proto = proto_name(n.proto);
    alloc::format!("karte {} nimmt {proto} {} nutzer {}", n.karte.name(), n.port, n.nutzer)
}

pub(crate) fn nutzer_zeile(uid: u32, netze: Option<&[Karte]>) -> String {
    let was = match netze {
        None => String::from("frei"),
        Some([]) => String::from("aus"),
        Some(n) => {
            let namen: Vec<&str> = n.iter().map(Karte::name).collect();
            alloc::format!("nur {}", namen.join(","))
        }
    };
    alloc::format!("nutzer {uid} {was}")
}
