//! # ultar-integritaet – Prüfsumme je Block für `/data` (Entscheidung des Inhabers 21.12.2026, P3.6)
//!
//! Die Datenpartition ist mit `aes-xts-plain64` verschlüsselt (LUKS2). XTS hält den Inhalt geheim,
//! erkennt aber keine Änderung: wer die Platte bei abgeschaltetem Gerät in die Hand bekommt, kann einen
//! Sektor durch Zufall ersetzen oder auf einen älteren Stand zurücksetzen, und das Dateisystem liest
//! Unsinn oder Altes, ohne es zu merken. Wie `dm-integrity` mit HMAC bekommt hier jeder 512-Byte-Sektor
//! eine **Marke**: HMAC-SHA256 (auf 16 Bytes gekürzt) über die Sektornummer und den Chiffretext, mit
//! einem eigenen Schlüssel, der aus dem Hauptschlüssel des Datenträgers abgeleitet ist
//! ([`Schluessel::ableiten`]). Ein Sektor, dessen Marke nicht stimmt, wird nicht gelesen:
//! [`Fehler::Manipuliert`] (der Kern antwortet `EIO` und meldet den Block).
//!
//! **Aufbau des Datensegments** (hinter den LUKS2-Metadaten):
//!
//! * Sektor 0: der Kopf ([`kopf`]): Marke `ULTINT01`, Zahl der nutzbaren Sektoren, HMAC über den Kopf.
//!   Ohne gültigen Kopf ist ein Segment eines ohne Prüfsummen (ältere Installationen).
//! * danach Gruppen zu [`JE_GRUPPE`] + 1 Sektoren: 16 Datensektoren, dann ein Markensektor mit 16
//!   Einträgen zu 32 Bytes – **zwei** Marken je Datensektor: die neue und die vorige.
//!
//! **Bindung an die Marken (Fassung 2 des Kopfes):** der Tweak eines Datensektors ist seine Nummer plus
//! [`VERSATZ`], den kein Segment ohne Prüfsummen erreicht. Der Chiffretext ist damit nur zusammen mit Kopf
//! und Marken lesbar; ein Segment, dem sie genommen wurden, öffnet nicht als eines ohne Prüfsummen.
//! Segmente der Fassung 1 (Laborabbilder vom 21./22.12.2026, ohne Versatz) werden weiter gelesen.
//!
//! **Stromausfall (warum zwei Marken statt eines Journals):** eine Platte mit flüchtigem Schreibspeicher
//! darf alles, was seit dem letzten Flush kam, in beliebiger Reihenfolge und Auswahl festschreiben. Der
//! Schreibweg ([`Integritaet::schreiben`]) hält deshalb eine Regel ein: **jede Fassung eines Sektors, die nach
//! einem Abbruch auf der Platte liegen kann, passt zu jeder Fassung seines Eintrags, die dort liegen kann.**
//!
//! * Überschreiben: erst der Markensektor (neue Marke, bisherige als vorige), **Flush**, dann die Daten. Bis
//!   die Daten fest sind, passen die alten zur vorigen Marke.
//! * Nie geschriebener Sektor (Eintrag aus Nullen, liest sich als Nullen): erst die Daten, **Flush**, dann die
//!   Marke. Bis sie fest ist, gilt der Sektor als nie geschrieben.
//! * Ein Sektor, dessen letztes Überschreiben noch nicht fest ist, bekommt vor dem nächsten einen Flush
//!   (sonst stünden drei Fassungen gegen zwei Marken).
//! * Sektoren, auf die noch nichts zeigt ([`Integritaet::schreiben_neu`]): Daten und Marken zusammen, ohne Flush und
//!   ohne die Regel. Das Dateisystem macht die Blöcke einer neuen Datei mit seinem eigenen Flush fest, bevor sein Journal
//!   sie einträgt; bis dahin darf jeder von ihnen unlesbar sein. Alle anderen Sektoren derselben Gruppen bleiben lesbar.
//!   So geht auch das Journal selbst hinaus: Was hinter seinem letzten Abschlussblock steht, zählt nicht.
//! * Nach dem Öffnen weiß niemand, ob ein Eintrag seine neue oder seine vorige Marke meint: die Gruppe wird
//!   vor ihrem ersten Überschreiben gelesen, die passende Marke gilt ([`Stand`]). So übersteht ein Sektor
//!   auch beliebig viele Abbrüche nacheinander.
//!
//! Ein Journal (wie `dm-integrity`) schriebe die Daten zweimal; hier kostet ein Auftrag einen Flush und je
//! Gruppe einen Markensektor. Platz: 1/17 ≈ 5,9 % (die Schätzung „ca. 3 %“ der Entscheidung galt einer Marke je
//! Sektor; die zweite macht das Journal überflüssig). Vorausgesetzt ist, was jedes Dateisystem voraussetzt: ein
//! 512-Byte-Sektor steht ganz oder gar nicht, und ein Flush, der Erfolg meldet, hat stattgefunden.
//!
//! **Was die Marken nicht verhindern (Restrisiko):** das Zurücksetzen eines Sektors um genau einen
//! Schreibvorgang (Daten und Markensektor zusammen auf den vorigen Stand), das Zurücksetzen der ganzen
//! Partition auf einen früheren Stand (wie bei `dm-integrity` ohne Zähler), und das Leeren eines Eintrags:
//! ein Eintrag aus Nullen heißt „nie geschrieben“, der Sektor liest sich als Nullen (kein fremder Inhalt).
//!
//! **Kosten:** die Marken eines größeren Zugriffs werden am Stück gelesen (mit den Daten dazwischen, bis zu
//! [`GRUPPEN_AM_STUECK`] Gruppen), wenn der Aufrufer Platz dafür gibt ([`platz_lesen`], [`platz_schreiben`]).
//! Geprüft wird jeder Sektor wie zuvor. Geschrieben wird je Auftrag in zwei Durchgängen mit einem Flush dazwischen,
//! zusammenhängende Sektoren in einem Befehl, die Stücke eines Durchgangs zusammen ([`Platte::schreiben_viele`]):
//! ein Befehl je Markensektor nacheinander machte am G1 aus 1 MiB zwölf Millisekunden (24.12.2026, 82 MB/s). Neue
//! Sektoren kosten einen Durchgang ohne Flush, gelesen werden nur die Gruppen am Rand.
//!
//! SHA-256 rechnet die Software der Kiste `sha2` oder, wer eine schnellere hat (der Kern mit den Befehlen des
//! Prozessors), gibt sie mit [`Schluessel::mit`] mit: gleiche Marken, nur schneller.
//!
//! Rein: keine Ein-/Ausgabe außer über [`Platte`], keine Speicheranforderung, `no_std`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use sha2::digest::generic_array::GenericArray;
use sha2::{Digest, Sha256};

mod schreiben;
pub use schreiben::{Fach, Stand};

/// Größe eines Sektors.
pub const SEKTOR: usize = 512;
/// Datensektoren je Gruppe (ein Markensektor dahinter).
pub const JE_GRUPPE: u64 = 16;
/// Sektoren je Gruppe auf der Platte.
pub const GRUPPE: u64 = JE_GRUPPE + 1;
/// Bytes je Eintrag im Markensektor: neue Marke, vorige Marke.
pub const EINTRAG: usize = 32;
/// Länge einer Marke.
pub const MARKE: usize = 16;
/// Gruppen, die höchstens am Stück gelesen werden (120 · 17 Sektoren = 1020 KiB). Eine Platte, die an mehreren
/// Befehlen zugleich arbeitet, teilt das Stück unter ihnen auf (NVMe: acht zu je 128 KiB, deshalb ein Vielfaches
/// von 15 Gruppen = 127,5 KiB).
pub const GRUPPEN_AM_STUECK: u64 = 120;
/// Stücke, die [`Platte::schreiben_viele`] höchstens auf einmal bekommt.
pub const ZUGLEICH: usize = 32;
/// Fassung des Kopfes, die [`kopf`] schreibt.
const FASSUNG: u64 = 2;
/// Tweak des logischen Sektors 0 (Fassung 2).
pub const VERSATZ: u64 = 1 << 62;
/// Kennung im Kopf.
pub const KENNUNG: [u8; 8] = *b"ULTINT01";

/// Rechnet ganze Blöcke zu 64 Bytes in einen Zustand von SHA-256 ein.
pub type Verdichter = fn(&mut [u32; 8], &[u8]);

/// Zustand von SHA-256 vor dem ersten Block (FIPS 180-4).
const ANFANG: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];
/// Bytes je Block von SHA-256.
const BLOCK: usize = 64;

/// [`Verdichter`] in Software.
fn weich(zustand: &mut [u32; 8], daten: &[u8]) {
    for block in daten.chunks_exact(BLOCK) {
        sha2::compress256(zustand, &[*GenericArray::from_slice(block)]);
    }
}

/// Schließt eine Nachricht von `n` Bytes in `p` ab, der ein Block (der Schlüssel) vorausging: 1-Bit, Nullen,
/// Länge in Bits. Die Zahl der Bytes bis zum Ende des letzten Blocks.
fn abschliessen(p: &mut [u8], n: usize) -> usize {
    let ende = (n + 9).next_multiple_of(BLOCK);
    p[n] = 0x80;
    p[ende - 8..ende].copy_from_slice(&((BLOCK + n) as u64 * 8).to_be_bytes());
    ende
}

fn ergebnis(zustand: [u32; 8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (b, w) in out.chunks_exact_mut(4).zip(zustand) {
        b.copy_from_slice(&w.to_be_bytes());
    }
    out
}

/// Der Schlüssel der Marken: die beiden SHA-256-Zustände nach dem Schlüsselblock von HMAC (je Marke
/// zwei Blöcke weniger zu rechnen; dieselben Marken).
#[derive(Clone)]
pub struct Schluessel {
    innen: [u32; 8],
    aussen: [u32; 8],
    verdichten: Verdichter,
}

impl Drop for Schluessel {
    fn drop(&mut self) {
        (self.innen, self.aussen) = ([0; 8], [0; 8]);
        // sonst dürfte der Übersetzer die Nullen weglassen
        core::hint::black_box((&mut self.innen, &mut self.aussen));
    }
}

impl Schluessel {
    fn neu(key: &[u8; 32]) -> Schluessel {
        let mut k = [0u8; BLOCK];
        k[..32].copy_from_slice(key);
        let (mut innen, mut aussen) = (ANFANG, ANFANG);
        weich(&mut innen, &k.map(|b| b ^ 0x36));
        weich(&mut aussen, &k.map(|b| b ^ 0x5c));
        Schluessel {
            innen,
            aussen,
            verdichten: weich,
        }
    }

    /// HMAC-SHA256 über `teile`, zusammen höchstens ein Sektor und seine Nummer.
    fn hmac(&self, teile: &[&[u8]]) -> [u8; 32] {
        let mut p = [0u8; SEKTOR + BLOCK];
        let mut n = 0;
        for t in teile {
            p[n..n + t.len()].copy_from_slice(t);
            n += t.len();
        }
        let ende = abschliessen(&mut p, n);
        let mut innen = self.innen;
        (self.verdichten)(&mut innen, &p[..ende]);
        let mut q = [0u8; BLOCK];
        q[..32].copy_from_slice(&ergebnis(innen));
        abschliessen(&mut q, 32);
        let mut aussen = self.aussen;
        (self.verdichten)(&mut aussen, &q);
        ergebnis(aussen)
    }
}

impl Schluessel {
    /// Der Schlüssel der Marken, abgeleitet aus dem Hauptschlüssel des Datenträgers (64 Bytes bei
    /// `aes-xts-plain64` 512 Bit): HMAC-SHA256(SHA256(Hauptschlüssel), Zweck). Kein zweites
    /// Geheimnis: wer `/data` öffnen kann, kann auch die Marken prüfen; wer es nicht kann, kann keine
    /// gültige Marke machen.
    pub fn ableiten(haupt: &[u8]) -> Schluessel {
        let h: [u8; 32] = Sha256::digest(haupt).into();
        Schluessel::neu(&Schluessel::neu(&h).hmac(&[b"ultar-integritaet-v1 marken"]))
    }

    /// Derselbe Schlüssel, der von jetzt an mit `verdichten` rechnet.
    pub fn mit(mut self, verdichten: Verdichter) -> Schluessel {
        self.verdichten = verdichten;
        self
    }

    /// Die Marke des Sektors `lba` (logische Nummer) mit dem Chiffretext `ct`.
    pub fn marke(&self, lba: u64, ct: &[u8]) -> [u8; MARKE] {
        let m = self.hmac(&[b"S", &lba.to_le_bytes(), ct]);
        let mut out = [0u8; MARKE];
        out.copy_from_slice(&m[..MARKE]);
        out
    }
}

/// Physische Nummer (im Segment) des logischen Sektors `lba`.
pub const fn daten_sektor(lba: u64) -> u64 {
    1 + lba / JE_GRUPPE * GRUPPE + lba % JE_GRUPPE
}

/// Physische Nummer des Markensektors der Gruppe von `lba`.
pub const fn marken_sektor(lba: u64) -> u64 {
    1 + lba / JE_GRUPPE * GRUPPE + JE_GRUPPE
}

/// Nutzbare (logische) Sektoren eines Segments von `physisch` Sektoren: nur ganze Gruppen (der
/// Markensektor steht am Ende seiner Gruppe; ein Rest unter [`GRUPPE`] Sektoren bleibt ungenutzt).
pub const fn nutzbar(physisch: u64) -> u64 {
    if physisch == 0 {
        return 0;
    }
    (physisch - 1) / GRUPPE * JE_GRUPPE
}

/// Zahl der Gruppen, die `sektoren` logische Sektoren ab `lba` berühren.
const fn gruppen(lba: u64, sektoren: u64) -> u64 {
    if sektoren == 0 {
        return 0;
    }
    (lba % JE_GRUPPE + sektoren - 1) / JE_GRUPPE + 1
}

/// Bytes Zwischenspeicher, mit denen [`Integritaet::lesen`] Daten und Marken am Stück liest (höchstens
/// [`GRUPPEN_AM_STUECK`] Gruppen; mit weniger wird je Gruppe gelesen).
pub const fn platz_lesen(lba: u64, sektoren: u64) -> usize {
    let g = gruppen(lba, sektoren);
    let g = if g > GRUPPEN_AM_STUECK {
        GRUPPEN_AM_STUECK
    } else {
        g
    };
    (g * GRUPPE) as usize * SEKTOR
}

/// Bytes Zwischenspeicher, mit denen [`Integritaet::schreiben`] den Auftrag am Stück schreibt (die berührten
/// Gruppen, wie sie auf der Platte liegen).
pub const fn platz_schreiben(lba: u64, sektoren: u64) -> usize {
    (gruppen(lba, sektoren) * GRUPPE) as usize * SEKTOR
}

/// Bytes Zwischenspeicher, die [`Integritaet::schreiben`] mindestens braucht (eine Gruppe).
pub const PLATZ_MIN: usize = GRUPPE as usize * SEKTOR;

/// Der Kopf (Sektor 0) für ein neues Segment mit `logisch` nutzbaren Sektoren.
pub fn kopf(k: &Schluessel, logisch: u64) -> [u8; SEKTOR] {
    kopf_fassung(k, logisch, FASSUNG)
}

fn kopf_fassung(k: &Schluessel, logisch: u64, fassung: u64) -> [u8; SEKTOR] {
    let mut s = [0u8; SEKTOR];
    s[..8].copy_from_slice(&KENNUNG);
    s[8..16].copy_from_slice(&fassung.to_le_bytes());
    s[16..24].copy_from_slice(&logisch.to_le_bytes());
    s[24..32].copy_from_slice(&JE_GRUPPE.to_le_bytes());
    let m = k.hmac(&[b"K", &s[..480]]);
    s[480..].copy_from_slice(&m);
    s
}

/// Ob `s` die Kennung eines Kopfes trägt (gültig oder nicht).
pub fn hat_kennung(s: &[u8]) -> bool {
    s.len() >= 8 && s[..8] == KENNUNG
}

/// Was ein gültiger Kopf sagt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kopf {
    /// Nutzbare Sektoren.
    pub logisch: u64,
    versatz: u64,
}

/// Der Inhalt eines gültigen Kopfes; `None`: keine Kennung, falscher Schlüssel, verändert,
/// unbekannte Fassung.
pub fn kopf_pruefen(k: &Schluessel, s: &[u8; SEKTOR]) -> Option<Kopf> {
    if !hat_kennung(s) || s[24..32] != JE_GRUPPE.to_le_bytes() {
        return None;
    }
    let m = k.hmac(&[b"K", &s[..480]]);
    if !gleich(&m, &s[480..]) {
        return None;
    }
    let zahl = |a: usize| {
        let mut n = [0u8; 8];
        n.copy_from_slice(&s[a..a + 8]);
        u64::from_le_bytes(n)
    };
    let versatz = match zahl(8) {
        1 => 0,
        FASSUNG => VERSATZ,
        _ => return None,
    };
    Some(Kopf {
        logisch: zahl(16),
        versatz,
    })
}

/// Vergleich in fester Zeit.
fn gleich(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Die Platte meldete einen Fehler (Einzelheiten kennt der Aufrufer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plattenfehler;

/// Zugriff auf das Datensegment in ganzen Sektoren (physische Nummern ab dem Kopf).
pub trait Platte {
    /// Liest `buf.len() / 512` Sektoren ab `sektor`.
    fn lesen(&mut self, sektor: u64, buf: &mut [u8]) -> Result<(), Plattenfehler>;
    /// Schreibt `buf.len() / 512` Sektoren ab `sektor`.
    fn schreiben(&mut self, sektor: u64, buf: &[u8]) -> Result<(), Plattenfehler>;
    /// Schreibt mehrere Stücke (Sektor, ganze Sektoren; höchstens [`ZUGLEICH`], sie überlappen nicht). Zwischen
    /// ihnen gilt keine Reihenfolge: eine Platte, die an mehreren Befehlen zugleich arbeitet, bekommt sie zusammen.
    fn schreiben_viele(&mut self, stuecke: &[(u64, &[u8])]) -> Result<(), Plattenfehler> {
        stuecke.iter().try_for_each(|(s, b)| self.schreiben(*s, b))
    }
    /// Flush: macht alles bisher Geschriebene fest. Wer ein Segment beschreibt, das nach einem Abbruch ohnehin
    /// neu angelegt wird (Installer, Werkzeuge auf Abbilddateien), darf hier nichts tun.
    fn sichern(&mut self) -> Result<(), Plattenfehler>;
}

/// Die Verschlüsselung der Datensektoren; `lba` ist der Tweak des ersten Sektors (seine logische Nummer
/// plus [`VERSATZ`]).
pub trait Chiffre {
    /// Verschlüsselt die Sektoren ab `lba` an Ort und Stelle.
    fn verschluesseln(&self, lba: u64, buf: &mut [u8]);
    /// Entschlüsselt die Sektoren ab `lba` an Ort und Stelle.
    fn entschluesseln(&self, lba: u64, buf: &mut [u8]);
}

/// Warum ein Zugriff scheiterte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fehler {
    /// Die Platte meldete einen Fehler.
    Platte,
    /// Die Marke des logischen Sektors stimmt nicht: der Block wurde verändert.
    Manipuliert(u64),
    /// Außerhalb des Segments oder keine ganzen Sektoren.
    Ausserhalb,
    /// Der Zwischenspeicher fürs Schreiben ist zu klein.
    Zwischenspeicher,
}

/// Ein Segment mit Prüfsummen.
pub struct Integritaet {
    k: Schluessel,
    logisch: u64,
    versatz: u64,
}

impl Integritaet {
    /// Für ein neues Segment mit `logisch` nutzbaren Sektoren (sein Kopf: [`kopf`]).
    pub fn neu(k: Schluessel, logisch: u64) -> Integritaet {
        Integritaet {
            k,
            logisch,
            versatz: VERSATZ,
        }
    }

    /// Für ein vorhandenes Segment mit dem Kopf `kopf` (aus [`kopf_pruefen`]).
    pub fn oeffnen(k: Schluessel, kopf: Kopf) -> Integritaet {
        Integritaet {
            k,
            logisch: kopf.logisch,
            versatz: kopf.versatz,
        }
    }

    /// Nutzbare Sektoren.
    pub fn sektoren(&self) -> u64 {
        self.logisch
    }

    fn bereich(&self, lba: u64, len: usize) -> Result<u64, Fehler> {
        let n = (len / SEKTOR) as u64;
        if !len.is_multiple_of(SEKTOR) || lba.checked_add(n).is_none_or(|e| e > self.logisch) {
            return Err(Fehler::Ausserhalb);
        }
        Ok(n)
    }

    /// Prüft den Lauf `teil` (Chiffretext ab dem logischen Sektor `l`, innerhalb einer Gruppe) gegen den
    /// Markensektor der Gruppe und entschlüsselt ihn erst danach.
    fn pruefen_und_entschluesseln(
        &self,
        c: &dyn Chiffre,
        l: u64,
        teil: &mut [u8],
        marken: &[u8],
    ) -> Result<(), Fehler> {
        let i = (l % JE_GRUPPE) as usize;
        let mut leer = [false; JE_GRUPPE as usize];
        for (j, ct) in teil.chunks_exact(SEKTOR).enumerate() {
            let e = &marken[(i + j) * EINTRAG..(i + j + 1) * EINTRAG];
            if e.iter().all(|b| *b == 0) {
                leer[j] = true;
                continue;
            }
            let m = self.k.marke(l + j as u64, ct);
            if !gleich(&m, &e[..MARKE]) && !gleich(&m, &e[MARKE..]) {
                return Err(Fehler::Manipuliert(l + j as u64));
            }
        }
        c.entschluesseln(self.versatz + l, teil);
        for (s, leer) in teil.chunks_exact_mut(SEKTOR).zip(leer) {
            if leer {
                s.fill(0);
            }
        }
        Ok(())
    }

    /// Liest die logischen Sektoren ab `lba` nach `buf`, prüft jede Marke vor dem Entschlüsseln.
    /// `zwischen` ([`platz_lesen`]) spart Befehle an die Platte; leer ist erlaubt.
    pub fn lesen(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        lba: u64,
        buf: &mut [u8],
        zwischen: &mut [u8],
    ) -> Result<(), Fehler> {
        let n = self.bereich(lba, buf.len())?;
        let fenster = (zwischen.len() / SEKTOR) as u64 / GRUPPE;
        let mut fertig = 0u64;
        let mut marken = [0u8; SEKTOR];
        // das Stück der Platte in `zwischen`: Sektoren `von..bis`
        let (mut von, mut bis) = (0u64, 0u64);
        while fertig < n {
            let l = lba + fertig;
            let lauf = (JE_GRUPPE - l % JE_GRUPPE).min(n - fertig);
            let teil = &mut buf[fertig as usize * SEKTOR..(fertig + lauf) as usize * SEKTOR];
            if fenster == 0 {
                p.lesen(daten_sektor(l), teil).map_err(|_| Fehler::Platte)?;
                p.lesen(marken_sektor(l), &mut marken)
                    .map_err(|_| Fehler::Platte)?;
                self.pruefen_und_entschluesseln(c, l, teil, &marken)?;
            } else {
                if marken_sektor(l) >= bis {
                    let g = gruppen(l, n - fertig).min(fenster);
                    von = daten_sektor(l);
                    bis = marken_sektor(l) + (g - 1) * GRUPPE + 1;
                    p.lesen(von, &mut zwischen[..(bis - von) as usize * SEKTOR])
                        .map_err(|_| Fehler::Platte)?;
                }
                let d = (daten_sektor(l) - von) as usize * SEKTOR;
                let m = (marken_sektor(l) - von) as usize * SEKTOR;
                teil.copy_from_slice(&zwischen[d..d + teil.len()]);
                self.pruefen_und_entschluesseln(c, l, teil, &zwischen[m..m + SEKTOR])?;
            }
            fertig += lauf;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
