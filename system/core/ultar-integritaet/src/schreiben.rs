//! Der Schreibweg: in welcher Reihenfolge Marken und Daten auf die Platte kommen, damit nach einem
//! Stromausfall jeder Sektor lesbar ist – auch wenn die Platte Geschriebenes umsortiert, solange kein
//! Flush kam (Ablauf und Begründung: Kopf der Crate, „Stromausfall“).

use crate::{
    gleich, marken_sektor, Chiffre, Fehler, Integritaet, Platte, EINTRAG, GRUPPE,
    GRUPPEN_AM_STUECK, JE_GRUPPE, MARKE, SEKTOR,
};

const JE: usize = JE_GRUPPE as usize;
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

/// Schreibt die Sektoren des Fensters `buf` (ab `erster`), die `was` verlangt, in möglichst wenigen Befehlen.
fn laeufe(
    p: &mut dyn Platte,
    erster: u64,
    buf: &[u8],
    was: impl Fn(usize) -> Tun,
) -> Result<bool, Fehler> {
    let n = buf.len() / SEKTOR;
    let (mut i, mut etwas) = (0, false);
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
        p.schreiben(erster + von as u64, &buf[von * SEKTOR..bis * SEKTOR])
            .map_err(|_| Fehler::Platte)?;
        etwas = true;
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
            let r = self.fenster(p, c, l, teil, buf, stand);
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
        let g0 = l / JE_GRUPPE;
        let g = buf.len() / (GRUPPE as usize * SEKTOR);
        let erster = 1 + g0 * GRUPPE;
        let bis = l + (data.len() / SEKTOR) as u64;
        let platte = |_| Fehler::Platte;
        if g == 1 && stand.bekannt(g0) {
            p.lesen(marken_sektor(l), &mut buf[JE * SEKTOR..])
                .map_err(platte)?;
        } else {
            let am_stueck = (GRUPPEN_AM_STUECK * GRUPPE) as usize * SEKTOR;
            for (i, b) in buf.chunks_mut(am_stueck).enumerate() {
                p.lesen(erster + i as u64 * GRUPPEN_AM_STUECK * GRUPPE, b)
                    .map_err(platte)?;
            }
        }
        // gehört Sektor `j` der Gruppe `gi` zu diesem Auftrag?
        let gefragt = |gi: usize, j: usize| {
            let s = (g0 + gi as u64) * JE_GRUPPE + j as u64;
            (l..bis).contains(&s)
        };
        let (mut ueberschrieben, mut berichtigt) = (false, false);
        for (gi, gruppe) in buf.chunks_exact_mut(GRUPPE as usize * SEKTOR).enumerate() {
            let nr = g0 + gi as u64;
            let (daten, marken) = gruppe.split_at_mut(JE * SEKTOR);
            let geprueft = stand.bekannt(nr);
            for (j, e) in marken.chunks_exact_mut(EINTRAG).enumerate() {
                if leer(e) {
                    continue;
                }
                ueberschrieben |= gefragt(gi, j);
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
        // was jetzt als vorige Marke gilt, muss die einzige Fassung sein, die auf der Platte stehen kann
        let (von_offen, bis_offen) = stand.offen;
        let trifft = von_offen < bis && l < bis_offen;
        if (berichtigt && bis_offen != 0) || (ueberschrieben && trifft) {
            p.sichern().map_err(platte)?;
            stand.gesichert();
        }
        // die neuen Daten an ihren Platz, die neuen Marken der überschriebenen Sektoren dazu
        let mut quelle = 0;
        for (gi, gruppe) in buf.chunks_exact_mut(GRUPPE as usize * SEKTOR).enumerate() {
            let nr = (g0 + gi as u64) * JE_GRUPPE;
            let von = (l.max(nr) - nr) as usize;
            let n = (bis.min(nr + JE_GRUPPE) - nr) as usize - von;
            let (daten, marken) = gruppe.split_at_mut(JE * SEKTOR);
            let ziel = &mut daten[von * SEKTOR..(von + n) * SEKTOR];
            ziel.copy_from_slice(&data[quelle..quelle + n * SEKTOR]);
            quelle += n * SEKTOR;
            c.verschluesseln(self.versatz + nr + von as u64, ziel);
            for (j, ct) in ziel.chunks_exact(SEKTOR).enumerate() {
                let e = &mut marken[(von + j) * EINTRAG..][..EINTRAG];
                if !leer(e) {
                    e.copy_within(..MARKE, MARKE);
                    e[..MARKE].copy_from_slice(&self.k.marke(nr + (von + j) as u64, ct));
                }
            }
        }
        let neu = |b: &[u8], gi: usize, j: usize| {
            gefragt(gi, j)
                && leer(&b[((gi * GRUPPE as usize + JE) * SEKTOR + j * EINTRAG)..][..EINTRAG])
        };
        // 1. Durchgang: Marken der überschriebenen, Daten der nie geschriebenen Sektoren
        let je = GRUPPE as usize;
        let b = &*buf;
        laeufe(p, erster, b, |i| {
            let (gi, j) = (i / je, i % je);
            if j < JE {
                return if neu(b, gi, j) {
                    Tun::Muss
                } else {
                    Tun::Lassen
                };
            }
            if berichtigt || (0..JE).any(|j| gefragt(gi, j) && !neu(b, gi, j)) {
                Tun::Muss
            } else {
                Tun::Darf
            }
        })?;
        p.sichern().map_err(platte)?;
        stand.gesichert();
        // 2. Durchgang: Daten der überschriebenen, Marken der nie geschriebenen Sektoren
        let mut frisch = false;
        for gi in 0..g {
            for j in 0..JE {
                if !neu(buf, gi, j) {
                    continue;
                }
                let s = (g0 + gi as u64) * JE_GRUPPE + j as u64;
                let at = (gi * je + j) * SEKTOR;
                let m = self.k.marke(s, &buf[at..at + SEKTOR]);
                let e = (gi * je + JE) * SEKTOR + j * EINTRAG;
                buf[e..e + MARKE].copy_from_slice(&m);
                frisch = true;
            }
        }
        let b = &*buf;
        // frische Sektoren sind die ohne vorige Marke
        let war_neu = |gi: usize, j: usize| {
            let e = (gi * je + JE) * SEKTOR + j * EINTRAG + MARKE;
            gefragt(gi, j) && leer(&b[e..e + MARKE])
        };
        laeufe(p, erster, b, |i| {
            let (gi, j) = (i / je, i % je);
            if j < JE {
                // frische Daten stehen schon dort; noch einmal kostete mehr als ein Befehl je Markensektor
                return if gefragt(gi, j) && !war_neu(gi, j) {
                    Tun::Muss
                } else {
                    Tun::Lassen
                };
            }
            if frisch && (0..JE).any(|j| war_neu(gi, j)) {
                Tun::Muss
            } else {
                Tun::Darf
            }
        })?;
        if ueberschrieben {
            stand.offen = (l, bis);
        }
        Ok(())
    }
}
