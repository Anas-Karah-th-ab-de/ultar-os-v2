//! Der Schreibweg: in welcher Reihenfolge Marken und Daten auf die Platte kommen, damit nach einem
//! Stromausfall jeder Sektor lesbar ist – auch wenn die Platte Geschriebenes umsortiert, solange kein
//! Flush kam (Ablauf und Begründung: Kopf der Crate, „Stromausfall“).

use crate::{
    gleich, marken_sektor, Chiffre, Fehler, Integritaet, Platte, EINTRAG, GRUPPE,
    GRUPPEN_AM_STUECK, JE_GRUPPE, MARKE, SEKTOR, ZUGLEICH,
};

const JE: usize = JE_GRUPPE as usize;
/// Sektoren je Gruppe auf der Platte (Daten und Markensektor).
const JE_ABBILD: usize = GRUPPE as usize;
/// Gruppen je Fach.
const JE_FACH: u64 = 512;

/// 512 aufeinanderfolgende Gruppen (4 MiB Daten): ob die neue Marke jedes Eintrags zu dem passt, was
/// auf der Platte liegt.
#[derive(Clone, Copy, Default)]
pub struct Fach {
    /// Nummer des Bereichs + 1; 0: leer
    bereich: u64,
    bekannt: [u64; (JE_FACH / 64) as usize],
}

/// Was der Schreibweg zwischen zwei Aufrufen wissen muss. Einer je geöffnetem Segment; er gilt nur,
/// solange niemand sonst das Segment beschreibt.
pub struct Stand<F> {
    faecher: F,
    /// Logische Sektoren `von..bis`, deren Daten überschrieben wurden, ohne dass ein Flush folgte.
    offen: (u64, u64),
}

/// Alles kann noch im Schreibspeicher der Platte liegen (nach dem Öffnen, nach einem Fehler).
const ALLES: (u64, u64) = (0, u64::MAX);

impl<F: AsMut<[Fach]>> Stand<F> {
    /// Für ein eben geöffnetes Segment. Mehr Fächer heißt weniger Nachprüfen: eine Gruppe, die in keinem
    /// Fach steht, wird vor dem Überschreiben gelesen und geprüft. Leer ist erlaubt.
    pub fn neu(faecher: F) -> Stand<F> {
        Stand {
            faecher,
            offen: ALLES,
        }
    }

    /// Ein Flush der Platte ist durch (der Aufrufer hat ihn ausgelöst): alles Geschriebene ist fest.
    pub fn gesichert(&mut self) {
        self.offen = (0, 0);
    }

    /// Auch die Sektoren `von..bis` liegen vielleicht noch im Schreibspeicher der Platte.
    fn dazu(&mut self, von: u64, bis: u64) {
        let (a, b) = self.offen;
        self.offen = if b == 0 {
            (von, bis)
        } else {
            (a.min(von), b.max(bis))
        };
    }

    fn fach(&mut self, gruppe: u64) -> Option<(&mut Fach, usize, u64)> {
        let f = self.faecher.as_mut();
        let b = gruppe / JE_FACH;
        let i = b.checked_rem(f.len() as u64)? as usize;
        let bit = gruppe % JE_FACH;
        Some((&mut f[i], (bit / 64) as usize, 1 << (bit % 64)))
    }

    fn bekannt(&mut self, gruppe: u64) -> bool {
        self.fach(gruppe)
            .is_some_and(|(f, w, b)| f.bereich == gruppe / JE_FACH + 1 && f.bekannt[w] & b != 0)
    }

    fn merken(&mut self, gruppe: u64, ja: bool) {
        let nr = gruppe / JE_FACH + 1;
        if let Some((f, w, b)) = self.fach(gruppe) {
            if ja && f.bereich != nr {
                *f = Fach {
                    bereich: nr,
                    ..Fach::default()
                };
            }
            if ja {
                f.bekannt[w] |= b;
            } else if f.bereich == nr {
                f.bekannt[w] &= !b;
            }
        }
    }
}

/// Was mit einem Sektor des Fensters in einem der beiden Durchgänge zu tun ist.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tun {
    /// nicht schreiben
    Lassen,
    /// steht so schon auf der Platte: mitschreiben schadet nicht und spart einen Befehl
    Darf,
    Muss,
}

/// Schreibt die Sektoren des Fensters `buf` (ab `erster`), die `was` verlangt, in möglichst wenigen Stücken und
/// diese zusammen.
fn laeufe(
    p: &mut dyn Platte,
    erster: u64,
    buf: &[u8],
    was: impl Fn(usize) -> Tun,
) -> Result<bool, Fehler> {
    let n = buf.len() / SEKTOR;
    let (mut i, mut etwas) = (0, false);
    let (mut stuecke, mut voll) = ([(0u64, &buf[..0]); ZUGLEICH], 0);
    while i < n {
        if was(i) != Tun::Muss {
            i += 1;
            continue;
        }
        let von = i;
        let mut bis = i + 1;
        while i < n && was(i) != Tun::Lassen {
            i += 1;
            if was(i - 1) == Tun::Muss {
                bis = i;
            }
        }
        stuecke[voll] = (erster + von as u64, &buf[von * SEKTOR..bis * SEKTOR]);
        voll += 1;
        etwas = true;
        if voll == ZUGLEICH {
            p.schreiben_viele(&stuecke).map_err(|_| Fehler::Platte)?;
            voll = 0;
        }
    }
    if voll > 0 {
        p.schreiben_viele(&stuecke[..voll])
            .map_err(|_| Fehler::Platte)?;
    }
    Ok(etwas)
}

const fn leer(e: &[u8]) -> bool {
    let mut i = 0;
    while i < e.len() {
        if e[i] != 0 {
            return false;
        }
        i += 1;
    }
    true
}

/// Stelle des Markeneintrags von Sektor `j` der Gruppe `gi` im Fenster.
const fn eintrag(gi: usize, j: usize) -> usize {
    (gi * JE_ABBILD + JE) * SEKTOR + j * EINTRAG
}

/// Was ein Fenster schreibt: die logischen Sektoren `l..bis`; es beginnt mit der Gruppe `g0`.
#[derive(Clone, Copy)]
struct Auftrag {
    l: u64,
    bis: u64,
    g0: u64,
}

impl Auftrag {
    /// Erster Sektor des Fensters auf der Platte.
    fn erster(self) -> u64 {
        1 + self.g0 * GRUPPE
    }

    /// Gehört Sektor `j` der Gruppe `gi` zu diesem Auftrag?
    fn gefragt(self, gi: usize, j: usize) -> bool {
        let s = (self.g0 + gi as u64) * JE_GRUPPE + j as u64;
        (self.l..self.bis).contains(&s)
    }

    /// Ein gefragter Sektor ohne Marke: nie geschrieben.
    fn neu(self, b: &[u8], gi: usize, j: usize) -> bool {
        self.gefragt(gi, j) && leer(&b[eintrag(gi, j)..][..EINTRAG])
    }

    /// Nach [`Integritaet::frische_marken`]: frische Sektoren sind die ohne vorige Marke.
    fn war_neu(self, b: &[u8], gi: usize, j: usize) -> bool {
        self.gefragt(gi, j) && leer(&b[eintrag(gi, j) + MARKE..][..MARKE])
    }

    /// Holt das Fenster von der Platte; von einer einzelnen geprüften Gruppe nur den Markensektor.
    fn lesen<F: AsMut<[Fach]>>(
        self,
        p: &mut dyn Platte,
        buf: &mut [u8],
        stand: &mut Stand<F>,
    ) -> Result<(), Fehler> {
        if buf.len() / (JE_ABBILD * SEKTOR) == 1 && stand.bekannt(self.g0) {
            return p
                .lesen(marken_sektor(self.g0 * JE_GRUPPE), &mut buf[JE * SEKTOR..])
                .map_err(|_| Fehler::Platte);
        }
        let am_stueck = (GRUPPEN_AM_STUECK * GRUPPE) as usize * SEKTOR;
        for (i, b) in buf.chunks_mut(am_stueck).enumerate() {
            p.lesen(self.erster() + i as u64 * GRUPPEN_AM_STUECK * GRUPPE, b)
                .map_err(|_| Fehler::Platte)?;
        }
        Ok(())
    }

    /// 1. Durchgang: Marken der überschriebenen, Daten der nie geschriebenen Sektoren.
    fn erster_durchgang(
        self,
        p: &mut dyn Platte,
        b: &[u8],
        berichtigt: bool,
    ) -> Result<bool, Fehler> {
        laeufe(p, self.erster(), b, |i| {
            let (gi, j) = (i / JE_ABBILD, i % JE_ABBILD);
            if j < JE {
                return if self.neu(b, gi, j) {
                    Tun::Muss
                } else {
                    Tun::Lassen
                };
            }
            if berichtigt || (0..JE).any(|j| self.gefragt(gi, j) && !self.neu(b, gi, j)) {
                Tun::Muss
            } else {
                Tun::Darf
            }
        })
    }

    /// 2. Durchgang: Daten der überschriebenen, Marken der nie geschriebenen Sektoren.
    fn zweiter_durchgang(self, p: &mut dyn Platte, b: &[u8], frisch: bool) -> Result<bool, Fehler> {
        laeufe(p, self.erster(), b, |i| {
            let (gi, j) = (i / JE_ABBILD, i % JE_ABBILD);
            if j < JE {
                // frische Daten stehen schon dort; noch einmal kostete mehr als ein Befehl je Markensektor
                return if self.gefragt(gi, j) && !self.war_neu(b, gi, j) {
                    Tun::Muss
                } else {
                    Tun::Lassen
                };
            }
            if frisch && (0..JE).any(|j| self.war_neu(b, gi, j)) {
                Tun::Muss
            } else {
                Tun::Darf
            }
        })
    }
}

impl Integritaet {
    /// Schreibt `data` ab dem logischen Sektor `lba`. Nach `Ok` ist es gelesen wie geschrieben, fest ist es
    /// erst nach dem nächsten Flush (wie bei jeder Platte). `zwischen` mit [`crate::platz_schreiben`] Bytes
    /// schreibt am Stück mit einem Flush, mit weniger (mindestens [`crate::PLATZ_MIN`]) in Teilen.
    pub fn schreiben<F: AsMut<[Fach]>>(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        lba: u64,
        data: &[u8],
        zwischen: &mut [u8],
        stand: &mut Stand<F>,
    ) -> Result<(), Fehler> {
        self.in_fenstern(lba, data, zwischen, stand, |l, teil, buf, stand| {
            self.fenster(p, c, l, teil, buf, stand)
        })
    }

    /// Wie [`Integritaet::schreiben`], für Sektoren, auf die noch nichts zeigt: ein Dateisystem mit Journal macht die
    /// Blöcke einer neuen Datei mit einem Flush fest, bevor es sie einträgt. Bis zu diesem Flush darf jeder von ihnen
    /// nach einem Abbruch unlesbar sein ([`Fehler::Manipuliert`]); alle anderen Sektoren bleiben lesbar. Daten und
    /// Marken gehen darum zusammen hinaus, in einem Stück und ohne Flush, und von Gruppen, die ganz neu beschrieben
    /// werden, wird nichts gelesen.
    pub fn schreiben_neu<F: AsMut<[Fach]>>(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        lba: u64,
        data: &[u8],
        zwischen: &mut [u8],
        stand: &mut Stand<F>,
    ) -> Result<(), Fehler> {
        self.in_fenstern(lba, data, zwischen, stand, |l, teil, buf, stand| {
            self.fenster_neu(p, c, l, teil, buf, stand)
        })
    }

    /// Teilt den Auftrag in Fenster, die in `zwischen` passen, und schreibt jedes mit `eines`.
    fn in_fenstern<F: AsMut<[Fach]>>(
        &self,
        lba: u64,
        data: &[u8],
        zwischen: &mut [u8],
        stand: &mut Stand<F>,
        mut eines: impl FnMut(u64, &[u8], &mut [u8], &mut Stand<F>) -> Result<(), Fehler>,
    ) -> Result<(), Fehler> {
        let n = self.bereich(lba, data.len())?;
        let platz = zwischen.len() as u64 / (GRUPPE * SEKTOR as u64);
        if platz == 0 {
            return Err(Fehler::Zwischenspeicher);
        }
        let mut l = lba;
        while l < lba + n {
            let g0 = l / JE_GRUPPE;
            let bis = ((g0 + platz) * JE_GRUPPE).min(lba + n);
            let g = (bis - 1) / JE_GRUPPE + 1 - g0;
            let teil = &data[(l - lba) as usize * SEKTOR..(bis - lba) as usize * SEKTOR];
            let buf = &mut zwischen[..(g * GRUPPE) as usize * SEKTOR];
            let r = eines(l, teil, buf, stand);
            for i in g0..g0 + g {
                stand.merken(i, r.is_ok());
            }
            if r.is_err() {
                // was davon auf der Platte steht, weiß niemand
                stand.offen = ALLES;
                return r;
            }
            l = bis;
        }
        Ok(())
    }

    /// Ganze Gruppen am Stück; `buf` ist ihr Abbild auf der Platte (Daten und Markensektoren).
    fn fenster<F: AsMut<[Fach]>>(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        l: u64,
        data: &[u8],
        buf: &mut [u8],
        stand: &mut Stand<F>,
    ) -> Result<(), Fehler> {
        let a = Auftrag {
            l,
            bis: l + (data.len() / SEKTOR) as u64,
            g0: l / JE_GRUPPE,
        };
        a.lesen(p, buf, stand)?;
        let (ueberschrieben, berichtigt) = self.berichtigen(a, buf, stand);
        // was jetzt als vorige Marke gilt, muss die einzige Fassung sein, die auf der Platte stehen kann
        let (von_offen, bis_offen) = stand.offen;
        let trifft = von_offen < a.bis && l < bis_offen;
        if (berichtigt && bis_offen != 0) || (ueberschrieben && trifft) {
            p.sichern().map_err(|_| Fehler::Platte)?;
            stand.gesichert();
        }
        self.eintragen(c, a, data, buf, false);
        a.erster_durchgang(p, buf, berichtigt)?;
        p.sichern().map_err(|_| Fehler::Platte)?;
        stand.gesichert();
        let frisch = self.frische_marken(a, buf);
        a.zweiter_durchgang(p, buf, frisch)?;
        if ueberschrieben {
            stand.offen = (l, a.bis);
        }
        Ok(())
    }

    /// [`Integritaet::fenster`] für Sektoren, auf die nichts zeigt: ein Durchgang ohne Flush.
    fn fenster_neu<F: AsMut<[Fach]>>(
        &self,
        p: &mut dyn Platte,
        c: &dyn Chiffre,
        l: u64,
        data: &[u8],
        buf: &mut [u8],
        stand: &mut Stand<F>,
    ) -> Result<(), Fehler> {
        let a = Auftrag {
            l,
            bis: l + (data.len() / SEKTOR) as u64,
            g0: l / JE_GRUPPE,
        };
        // am Rand liegen Sektoren, die bleiben: ihre Einträge stehen im selben Markensektor
        let gruppen = buf.len() / (JE_ABBILD * SEKTOR);
        let mut berichtigt = false;
        for (gi, gruppe) in buf.chunks_exact_mut(JE_ABBILD * SEKTOR).enumerate() {
            let innen = gi > 0 && gi + 1 < gruppen;
            if innen || (0..JE).all(|j| a.gefragt(gi, j)) {
                continue;
            }
            let rand = Auftrag {
                g0: a.g0 + gi as u64,
                ..a
            };
            rand.lesen(p, gruppe, stand)?;
            berichtigt |= self.berichtigen(rand, gruppe, stand).1;
        }
        if berichtigt && stand.offen.1 != 0 {
            p.sichern().map_err(|_| Fehler::Platte)?;
            stand.gesichert();
        }
        self.eintragen(c, a, data, buf, true);
        laeufe(p, a.erster(), buf, |i| {
            let (gi, j) = (i / JE_ABBILD, i % JE_ABBILD);
            if j == JE || a.gefragt(gi, j) {
                Tun::Muss
            } else {
                Tun::Lassen
            }
        })?;
        stand.dazu(l, a.bis);
        Ok(())
    }

    /// Setzt in `buf` die vorige Marke als geltende ein, wo nur sie zu den Daten passt. Liefert, ob der
    /// Auftrag schon Geschriebenes überschreibt und ob etwas berichtigt wurde.
    fn berichtigen<F: AsMut<[Fach]>>(
        &self,
        a: Auftrag,
        buf: &mut [u8],
        stand: &mut Stand<F>,
    ) -> (bool, bool) {
        let (mut ueberschrieben, mut berichtigt) = (false, false);
        for (gi, gruppe) in buf.chunks_exact_mut(JE_ABBILD * SEKTOR).enumerate() {
            let nr = a.g0 + gi as u64;
            let (daten, marken) = gruppe.split_at_mut(JE * SEKTOR);
            let geprueft = stand.bekannt(nr);
            for (j, e) in marken.chunks_exact_mut(EINTRAG).enumerate() {
                if leer(e) {
                    continue;
                }
                ueberschrieben |= a.gefragt(gi, j);
                if geprueft {
                    continue;
                }
                // die vorige Marke passt (Abbruch zwischen Marke und Daten): sie ist die geltende
                let m = self
                    .k
                    .marke(nr * JE_GRUPPE + j as u64, &daten[j * SEKTOR..][..SEKTOR]);
                if !gleich(&m, &e[..MARKE]) && gleich(&m, &e[MARKE..]) {
                    e.copy_within(MARKE.., 0);
                    berichtigt = true;
                }
            }
        }
        (ueberschrieben, berichtigt)
    }

    /// Die neuen Daten an ihren Platz in `buf`, die neuen Marken der überschriebenen Sektoren dazu; mit `neu` die
    /// aller Sektoren, und eine vorige Fassung haben sie dann nicht (beide Marken sind die neue).
    fn eintragen(&self, c: &dyn Chiffre, a: Auftrag, data: &[u8], buf: &mut [u8], neu: bool) {
        let mut quelle = 0;
        for (gi, gruppe) in buf.chunks_exact_mut(JE_ABBILD * SEKTOR).enumerate() {
            let nr = (a.g0 + gi as u64) * JE_GRUPPE;
            let von = (a.l.max(nr) - nr) as usize;
            let n = (a.bis.min(nr + JE_GRUPPE) - nr) as usize - von;
            let (daten, marken) = gruppe.split_at_mut(JE * SEKTOR);
            let ziel = &mut daten[von * SEKTOR..(von + n) * SEKTOR];
            ziel.copy_from_slice(&data[quelle..quelle + n * SEKTOR]);
            quelle += n * SEKTOR;
            c.verschluesseln(self.versatz + nr + von as u64, ziel);
            for (j, ct) in ziel.chunks_exact(SEKTOR).enumerate() {
                let e = &mut marken[(von + j) * EINTRAG..][..EINTRAG];
                if neu {
                    let m = self.k.marke(nr + (von + j) as u64, ct);
                    e[..MARKE].copy_from_slice(&m);
                    e[MARKE..].copy_from_slice(&m);
                } else if !leer(e) {
                    let m = self.k.marke(nr + (von + j) as u64, ct);
                    e.copy_within(..MARKE, MARKE);
                    // Rest einer früheren Nutzung der Platte, dessen erste Hälfte leer ist: eine leere vorige
                    // Marke hieße „nie geschrieben“ ([`Auftrag::war_neu`]), und der zweite Durchgang ließe die
                    // Daten weg. Eine gültige vorige Fassung gab es hier nicht.
                    if leer(&e[MARKE..]) {
                        e[MARKE..].copy_from_slice(&m);
                    }
                    e[..MARKE].copy_from_slice(&m);
                }
            }
        }
    }

    /// Die Marken der nie geschriebenen Sektoren in `buf` (deren Daten schon fest sind); ob es welche gab.
    fn frische_marken(&self, a: Auftrag, buf: &mut [u8]) -> bool {
        let mut frisch = false;
        for gi in 0..buf.len() / (JE_ABBILD * SEKTOR) {
            for j in 0..JE {
                if !a.neu(buf, gi, j) {
                    continue;
                }
                let s = (a.g0 + gi as u64) * JE_GRUPPE + j as u64;
                let at = (gi * JE_ABBILD + j) * SEKTOR;
                let m = self.k.marke(s, &buf[at..at + SEKTOR]);
                let e = eintrag(gi, j);
                buf[e..e + MARKE].copy_from_slice(&m);
                frisch = true;
            }
        }
        frisch
    }
}
