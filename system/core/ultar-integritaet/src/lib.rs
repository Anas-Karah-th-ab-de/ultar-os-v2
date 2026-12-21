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
//! **Warum zwei Marken statt eines Journals:** beim Schreiben kommt zuerst der Markensektor (neue Marke,
//! die bisherige als vorige), dann die Daten. Bricht der Strom dazwischen, liegen auf der Platte noch die
//! alten Daten – sie passen zur vorigen Marke und werden gelesen. Ein Journal (wie `dm-integrity`) wäre
//! ein zweiter Schreibvorgang je Block; so kostet ein Schreiben einen Markensektor je Gruppe (lesen und
//! schreiben), ein Lesen einen Markensektor je Gruppe. Platz: 1/17 ≈ 5,9 % (die Schätzung „ca. 3 %“
//! der Entscheidung galt einer Marke je Sektor; die zweite macht das Journal überflüssig).
//!
//! **Was die Marken nicht verhindern (Restrisiko):** das Zurücksetzen eines Sektors um genau einen
//! Schreibvorgang (Daten und Markensektor zusammen auf den vorigen Stand), das Zurücksetzen der ganzen
//! Partition auf einen früheren Stand (wie bei `dm-integrity` ohne Zähler), und das Leeren eines Eintrags:
//! ein Eintrag aus Nullen heißt „nie geschrieben“, der Sektor liest sich als Nullen (kein fremder Inhalt).
//! Zwei Abbrüche hintereinander zwischen Marke und Daten desselben Sektors machen ihn unlesbar
//! (Fehlalarm statt stiller Änderung).
//!
//! Rein: keine Ein-/Ausgabe außer über [`Platte`], keine Speicheranforderung, `no_std`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use sha2::{Digest, Sha256};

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
/// Kennung im Kopf.
pub const KENNUNG: [u8; 8] = *b"ULTINT01";

/// Der Schlüssel der Marken.
#[derive(Clone)]
pub struct Schluessel([u8; 32]);

impl Drop for Schluessel {
    fn drop(&mut self) {
        self.0 = [0; 32];
    }
}

fn hmac(key: &[u8; 32], teile: &[&[u8]]) -> [u8; 32] {
    let mut k = [0u8; 64];
    k[..32].copy_from_slice(key);
    let mut innen = Sha256::new();
    innen.update(k.map(|b| b ^ 0x36));
    for t in teile {
        innen.update(t);
    }
    let mut aussen = Sha256::new();
    aussen.update(k.map(|b| b ^ 0x5c));
    aussen.update(innen.finalize());
    k = [0; 64];
    let _ = k;
    aussen.finalize().into()
}

impl Schluessel {
    /// Der Schlüssel der Marken, abgeleitet aus dem Hauptschlüssel des Datenträgers (64 Bytes bei
    /// `aes-xts-plain64` 512 Bit): HMAC-SHA256(SHA256(Hauptschlüssel), Zweck). Kein zweites
    /// Geheimnis: wer `/data` öffnen kann, kann auch die Marken prüfen; wer es nicht kann, kann keine
    /// gültige Marke machen.
    pub fn ableiten(haupt: &[u8]) -> Schluessel {
        let h: [u8; 32] = Sha256::digest(haupt).into();
        Schluessel(hmac(&h, &[b"ultar-integritaet-v1 marken"]))
    }

    /// Die Marke des Sektors `lba` (logische Nummer) mit dem Chiffretext `ct`.
    pub fn marke(&self, lba: u64, ct: &[u8]) -> [u8; MARKE] {
        let m = hmac(&self.0, &[b"S", &lba.to_le_bytes(), ct]);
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

/// Der Kopf (Sektor 0) für ein Segment mit `logisch` nutzbaren Sektoren.
pub fn kopf(k: &Schluessel, logisch: u64) -> [u8; SEKTOR] {
    let mut s = [0u8; SEKTOR];
    s[..8].copy_from_slice(&KENNUNG);
    s[8..16].copy_from_slice(&1u64.to_le_bytes());
    s[16..24].copy_from_slice(&logisch.to_le_bytes());
    s[24..32].copy_from_slice(&JE_GRUPPE.to_le_bytes());
    let m = hmac(&k.0, &[b"K", &s[..480]]);
    s[480..].copy_from_slice(&m);
    s
}

/// Ob `s` die Kennung eines Kopfes trägt (gültig oder nicht).
pub fn hat_kennung(s: &[u8]) -> bool {
    s.len() >= 8 && s[..8] == KENNUNG
}

/// Die nutzbaren Sektoren aus einem gültigen Kopf; `None`: keine Kennung, falscher Schlüssel,
/// verändert, andere Fassung.
pub fn kopf_pruefen(k: &Schluessel, s: &[u8; SEKTOR]) -> Option<u64> {
    if !hat_kennung(s) || s[8..16] != 1u64.to_le_bytes() || s[24..32] != JE_GRUPPE.to_le_bytes() {
        return None;
    }
    let m = hmac(&k.0, &[b"K", &s[..480]]);
    if !gleich(&m, &s[480..]) {
        return None;
    }
    let mut n = [0u8; 8];
    n.copy_from_slice(&s[16..24]);
    Some(u64::from_le_bytes(n))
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
}

/// Die Verschlüsselung der Datensektoren (Tweak = logische Sektornummer, wie ohne Marken).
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
}

impl Integritaet {
    /// Für ein Segment mit `logisch` nutzbaren Sektoren (aus [`kopf_pruefen`]).
    pub fn neu(k: Schluessel, logisch: u64) -> Integritaet {
        Integritaet { k, logisch }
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

    /// Liest die logischen Sektoren ab `lba` nach `buf`, prüft jede Marke vor dem Entschlüsseln.
    pub fn lesen(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        lba: u64,
        buf: &mut [u8],
    ) -> Result<(), Fehler> {
        let n = self.bereich(lba, buf.len())?;
        let mut fertig = 0u64;
        let mut marken = [0u8; SEKTOR];
        while fertig < n {
            let l = lba + fertig;
            let i = (l % JE_GRUPPE) as usize;
            let lauf = (JE_GRUPPE - l % JE_GRUPPE).min(n - fertig);
            let teil = &mut buf[fertig as usize * SEKTOR..(fertig + lauf) as usize * SEKTOR];
            p.lesen(daten_sektor(l), teil).map_err(|_| Fehler::Platte)?;
            p.lesen(marken_sektor(l), &mut marken)
                .map_err(|_| Fehler::Platte)?;
            let mut leer = [false; JE_GRUPPE as usize];
            for j in 0..lauf as usize {
                let e = &marken[(i + j) * EINTRAG..(i + j + 1) * EINTRAG];
                if e.iter().all(|b| *b == 0) {
                    leer[j] = true;
                    continue;
                }
                let m = self
                    .k
                    .marke(l + j as u64, &teil[j * SEKTOR..(j + 1) * SEKTOR]);
                if !gleich(&m, &e[..MARKE]) && !gleich(&m, &e[MARKE..]) {
                    return Err(Fehler::Manipuliert(l + j as u64));
                }
            }
            c.entschluesseln(l, teil);
            for (j, l) in leer.iter().enumerate().take(lauf as usize) {
                if *l {
                    teil[j * SEKTOR..(j + 1) * SEKTOR].fill(0);
                }
            }
            fertig += lauf;
        }
        Ok(())
    }

    /// Schreibt `data` ab dem logischen Sektor `lba`: je Gruppe zuerst der Markensektor (neue Marke,
    /// bisherige als vorige), dann die verschlüsselten Daten. `zwischen` muss so groß sein wie `data`.
    pub fn schreiben(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        lba: u64,
        data: &[u8],
        zwischen: &mut [u8],
    ) -> Result<(), Fehler> {
        let n = self.bereich(lba, data.len())?;
        if zwischen.len() < data.len() {
            return Err(Fehler::Zwischenspeicher);
        }
        let ct = &mut zwischen[..data.len()];
        ct.copy_from_slice(data);
        c.verschluesseln(lba, ct);
        let mut fertig = 0u64;
        let mut marken = [0u8; SEKTOR];
        while fertig < n {
            let l = lba + fertig;
            let i = (l % JE_GRUPPE) as usize;
            let lauf = (JE_GRUPPE - l % JE_GRUPPE).min(n - fertig);
            let teil = &ct[fertig as usize * SEKTOR..(fertig + lauf) as usize * SEKTOR];
            p.lesen(marken_sektor(l), &mut marken)
                .map_err(|_| Fehler::Platte)?;
            for j in 0..lauf as usize {
                let e = &mut marken[(i + j) * EINTRAG..(i + j + 1) * EINTRAG];
                let alt: [u8; MARKE] = e[..MARKE].try_into().unwrap_or([0; MARKE]);
                e[..MARKE].copy_from_slice(
                    &self
                        .k
                        .marke(l + j as u64, &teil[j * SEKTOR..(j + 1) * SEKTOR]),
                );
                e[MARKE..].copy_from_slice(&alt);
            }
            p.schreiben(marken_sektor(l), &marken)
                .map_err(|_| Fehler::Platte)?;
            p.schreiben(daten_sektor(l), teil)
                .map_err(|_| Fehler::Platte)?;
            fertig += lauf;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
