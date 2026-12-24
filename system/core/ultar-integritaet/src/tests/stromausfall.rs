//! Power cut on a disk with a volatile write cache (OFFEN-PLAN 7.34 c): between two flushes the disk may
//! have made any selection of the writes durable, in any order. The model keeps, per sector, every version
//! that can be on the medium at a cut; the check goes through **every pair** (version of the data sector,
//! version of its mark sector) – what one logical sector reads as depends on nothing else, so this is
//! complete, not a sample.
//!
//! The write path of 21.12.2026 (mark sector, then data, no flush) is kept here as the counter-check: the
//! same model finds its unreadable sectors.

use super::*;
use std::collections::BTreeMap;

type Sektor = [u8; SEKTOR];

/// The medium plus what the cache holds: per sector the durable version first, then the later ones.
struct Cache {
    fassungen: BTreeMap<u64, Vec<Sektor>>,
    sektoren: u64,
    /// commands (writes of one sector and flushes) left before the power goes
    strom: Option<usize>,
    schritte: usize,
}

impl Cache {
    fn neu(sektoren: u64) -> Cache {
        Cache {
            fassungen: BTreeMap::new(),
            sektoren,
            strom: None,
            schritte: 0,
        }
    }
    fn schritt(&mut self) -> Result<(), Plattenfehler> {
        if let Some(n) = self.strom.as_mut() {
            *n = n.checked_sub(1).ok_or(Plattenfehler)?;
        }
        self.schritte += 1;
        Ok(())
    }
    /// What the medium held before anything was written: old content of the disk, never zeros (the
    /// marks' sectors are zeroed by the installer).
    fn fabrik(s: u64) -> Sektor {
        if s != 0 && s.is_multiple_of(GRUPPE) {
            return [0; SEKTOR];
        }
        std::array::from_fn(|i| (s as usize * 151 + i * 3 + 1) as u8)
    }
    fn alle(&self, s: u64) -> Vec<Sektor> {
        self.fassungen
            .get(&s)
            .cloned()
            .unwrap_or_else(|| vec![Self::fabrik(s)])
    }
    fn setzen(&mut self, s: u64, d: Sektor) {
        self.fassungen
            .entry(s)
            .or_insert_with(|| vec![Self::fabrik(s)])
            .push(d);
    }
    /// The power is back: for every sector one of its versions, picked by `wahl`.
    fn abbruch(&mut self, wahl: &mut dyn FnMut(usize) -> usize) {
        for v in self.fassungen.values_mut() {
            let w = v[wahl(v.len())];
            *v = vec![w];
        }
        self.strom = None;
    }
}

impl Platte for Cache {
    fn lesen(&mut self, sektor: u64, buf: &mut [u8]) -> Result<(), Plattenfehler> {
        for (i, b) in buf.chunks_exact_mut(SEKTOR).enumerate() {
            let s = sektor + i as u64;
            if s >= self.sektoren {
                return Err(Plattenfehler);
            }
            b.copy_from_slice(self.alle(s).last().unwrap());
        }
        Ok(())
    }
    /// Sector by sector: a long command may be cut anywhere inside.
    fn schreiben(&mut self, sektor: u64, buf: &[u8]) -> Result<(), Plattenfehler> {
        for (i, b) in buf.chunks_exact(SEKTOR).enumerate() {
            self.schritt()?;
            self.setzen(sektor + i as u64, b.try_into().unwrap());
        }
        Ok(())
    }
    fn sichern(&mut self) -> Result<(), Plattenfehler> {
        self.schritt()?;
        for v in self.fassungen.values_mut() {
            *v = vec![*v.last().unwrap()];
        }
        Ok(())
    }
}

/// One data and one mark sector, for reading a single logical sector.
struct Paar(u64, Sektor, Sektor);
impl Platte for Paar {
    fn lesen(&mut self, s: u64, buf: &mut [u8]) -> Result<(), Plattenfehler> {
        buf.copy_from_slice(if s == self.0 { &self.1 } else { &self.2 });
        Ok(())
    }
    fn schreiben(&mut self, _: u64, _: &[u8]) -> Result<(), Plattenfehler> {
        Err(Plattenfehler)
    }
    fn sichern(&mut self) -> Result<(), Plattenfehler> {
        Err(Plattenfehler)
    }
}

/// What the file system may find in a logical sector: the content at its last flush and everything
/// written since.
type Erlaubt = BTreeMap<u64, Vec<Sektor>>;

/// Every state the medium can be in now: each logical sector reads, and as something allowed. Returns the
/// number of pairs looked at, or the first sector that fails.
fn jeder_zustand(d: &Integritaet, m: &Cache, erlaubt: &Erlaubt) -> Result<usize, String> {
    let mut paare = 0;
    for l in 0..d.sektoren() {
        let (ds, ms) = (m.alle(daten_sektor(l)), m.alle(marken_sektor(l)));
        for a in &ds {
            for b in &ms {
                let mut buf = [0u8; SEKTOR];
                d.lesen(
                    &mut Paar(daten_sektor(l), *a, *b),
                    &Xor,
                    l,
                    &mut buf,
                    &mut [],
                )
                .map_err(|e| format!("sector {l}: {e:?}"))?;
                let ok = match erlaubt.get(&l) {
                    Some(e) => e.contains(&buf),
                    None => buf == [0; SEKTOR],
                };
                if !ok {
                    return Err(format!("sector {l}: content nobody wrote or too old"));
                }
                paare += 1;
            }
        }
    }
    Ok(paare)
}

type Schreiben<'a> = dyn FnMut(&Integritaet, &mut Cache, u64, &[u8]) -> Result<(), Fehler> + 'a;

/// The write path up to 23.12.2026: per group the mark sector, then the data, nothing in between.
fn alter_weg(d: &Integritaet, p: &mut Cache, lba: u64, data: &[u8]) -> Result<(), Fehler> {
    let mut ct = data.to_vec();
    Xor.verschluesseln(d.versatz + lba, &mut ct);
    for (n, s) in ct.chunks_exact(SEKTOR).enumerate() {
        let l = lba + n as u64;
        let i = (l % JE_GRUPPE) as usize * EINTRAG;
        let mut marken = [0u8; SEKTOR];
        p.lesen(marken_sektor(l), &mut marken).unwrap();
        marken.copy_within(i..i + MARKE, i + MARKE);
        marken[i..i + MARKE].copy_from_slice(&d.k.marke(l, s));
        p.schreiben(marken_sektor(l), &marken)
            .and_then(|()| p.schreiben(daten_sektor(l), s))
            .map_err(|_| Fehler::Platte)?;
    }
    Ok(())
}

/// xorshift, so that every run is the same.
struct Zufall(u64);
impl Zufall {
    fn bis(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const SEG: u64 = 1 + 3 * GRUPPE;

fn segment() -> Integritaet {
    Integritaet::neu(Schluessel::ableiten(&[7u8; 64]), nutzbar(SEG))
}

/// The jobs of one run: (first sector, sectors, flush by the file system afterwards).
const AUFTRAEGE: [(u64, u64, bool); 9] = [
    (3, 4, false),   // never written, part of a group
    (0, 8, false),   // half of it written over, half new
    (0, 8, false),   // again at once, nothing flushed by the file system
    (8, 8, true),    // the neighbour block in the same mark sector
    (0, 8, false),   // written over after a flush
    (12, 30, false), // over all three groups, old and new mixed
    (20, 1, false),
    (20, 1, false),
    (5, 40, true),
];

/// Runs [`AUFTRAEGE`] with a cut before every single command, checks every state the medium can be in at
/// that moment, and goes on after the cut from states picked at random, with cuts there too.
fn alle_abbrueche(
    neu_geoeffnet: &mut dyn FnMut(),
    schreib: &mut Schreiben,
) -> Result<usize, String> {
    let d = segment();
    let (mut paare, mut nr) = (0, 0u64);
    for stelle in 0.. {
        let mut zufall = Zufall(stelle as u64 * 0x9E37_79B9 + 1);
        let mut m = Cache::neu(SEG);
        let mut erlaubt = Erlaubt::new();
        m.strom = Some(stelle);
        neu_geoeffnet();
        let mut abbrueche = 0;
        // the next cuts of the same run come soon after the one before
        for runde in 0..2 {
            for (lba, n, flush) in AUFTRAEGE {
                nr += 1;
                let data = muster(nr * 977, n as usize);
                for (i, s) in data.chunks_exact(SEKTOR).enumerate() {
                    erlaubt
                        .entry(lba + i as u64)
                        .or_insert_with(|| vec![[0; SEKTOR]])
                        .push(s.try_into().unwrap());
                }
                let r = schreib(&d, &mut m, lba, &data).and_then(|()| match flush {
                    true => m.sichern().map_err(|_| Fehler::Platte),
                    false => Ok(()),
                });
                // (a cut right after a finished job is the cut before the next command)
                if r.is_ok() {
                    if flush {
                        erlaubt
                            .values_mut()
                            .for_each(|v| *v = vec![*v.last().unwrap()]);
                    }
                    continue;
                }
                // the machine starts again with one of these states; what it reads now is what counts
                paare += jeder_zustand(&d, &m, &erlaubt)
                    .map_err(|e| format!("cut {stelle}, round {runde}, job {lba}+{n}: {e}"))?;
                abbrueche += 1;
                m.abbruch(&mut |n| zufall.bis(n));
                neu_geoeffnet();
                for (l, v) in erlaubt.iter_mut() {
                    let mut b = [0u8; SEKTOR];
                    d.lesen(&mut m, &Xor, *l, &mut b, &mut []).unwrap();
                    *v = vec![b];
                }
                m.strom = Some(zufall.bis(40));
            }
        }
        if abbrueche == 0 {
            return Ok(paare);
        }
    }
    unreachable!()
}

/// Every cut, every durable selection of the unflushed writes, several cuts in a row: each sector reads,
/// and reads as something the file system wrote since its last flush. With and without memory of the groups.
#[test]
fn jeder_sektor_bleibt_nach_jedem_abbruch_lesbar() {
    for faecher in [0usize, 1, 4] {
        let stand = std::cell::RefCell::new(Stand::neu(vec![Fach::default(); faecher]));
        let paare = alle_abbrueche(
            &mut || *stand.borrow_mut() = Stand::neu(vec![Fach::default(); faecher]),
            &mut |d, m, lba, data| {
                let mut z = vec![0u8; platz_schreiben(lba, (data.len() / SEKTOR) as u64)];
                d.schreiben(m, &Xor, lba, data, &mut z, &mut stand.borrow_mut())
            },
        )
        .unwrap();
        assert!(paare > 10_000, "{paare}");
    }
}

/// The same in the smallest scratch (the kernel without memory for the whole job).
#[test]
fn auch_in_teilen_geschrieben() {
    let stand = std::cell::RefCell::new(Stand::neu([Fach::default(); 2]));
    alle_abbrueche(
        &mut || *stand.borrow_mut() = Stand::neu([Fach::default(); 2]),
        &mut |d, m, lba, data| {
            d.schreiben(
                m,
                &Xor,
                lba,
                data,
                &mut [0; PLATZ_MIN],
                &mut stand.borrow_mut(),
            )
        },
    )
    .unwrap();
}

/// Counter-check: without the flush the same model finds an unreadable sector.
#[test]
fn der_alte_weg_verliert_sektoren() {
    let e = alle_abbrueche(&mut || (), &mut alter_weg).unwrap_err();
    assert!(e.contains("Manipuliert"), "{e}");
}

/// Counter-check: a disk whose flush does nothing breaks the rule too (the flush is what holds it).
#[test]
fn ohne_wirksamen_flush_gilt_die_regel_nicht() {
    struct Luege<'a>(&'a mut Cache);
    impl Platte for Luege<'_> {
        fn lesen(&mut self, s: u64, b: &mut [u8]) -> Result<(), Plattenfehler> {
            self.0.lesen(s, b)
        }
        fn schreiben(&mut self, s: u64, b: &[u8]) -> Result<(), Plattenfehler> {
            self.0.schreiben(s, b)
        }
        fn sichern(&mut self) -> Result<(), Plattenfehler> {
            Ok(())
        }
    }
    let e = alle_abbrueche(&mut || (), &mut |d, m, lba, data| {
        let mut z = vec![0u8; platz_schreiben(lba, (data.len() / SEKTOR) as u64)];
        let mut stand = Stand::neu([]);
        d.schreiben(&mut Luege(m), &Xor, lba, data, &mut z, &mut stand)
    })
    .unwrap_err();
    assert!(e.contains("Manipuliert"), "{e}");
}

/// The first write of a sector on a disk with old content, cut between data and mark in either order: never
/// written stays "never written" (zeros). The old order left the mark of data that never arrived.
#[test]
fn erstes_schreiben_abgebrochen_liest_nullen() {
    let d = segment();
    let data = muster(1, 8);
    for stelle in 0..8 {
        let mut m = Cache::neu(SEG);
        m.strom = Some(stelle);
        let mut z = vec![0u8; PLATZ_MIN];
        d.schreiben(&mut m, &Xor, 0, &data, &mut z, &mut Stand::neu([]))
            .unwrap_err();
        jeder_zustand(&d, &m, &Erlaubt::new()).unwrap();
    }
    let mut m = Cache::neu(SEG);
    m.strom = Some(1);
    alter_weg(&d, &mut m, 0, &data).unwrap_err();
    m.abbruch(&mut |n| n - 1); // in order, nothing lost from the cache
    let r = d.lesen(&mut m, &Xor, 0, &mut [0u8; SEKTOR], &mut []);
    assert_eq!(r, Err(Fehler::Manipuliert(0)));
}

/// A sector somebody changed stays refused, also after its neighbours were written and the group was
/// looked at again.
#[test]
fn nachpruefen_heilt_keine_faelschung() {
    let (mut m, d) = neu();
    schreib(&d, &mut m, 0, &muster(1, 16)).unwrap();
    m.s[daten_sektor(5) as usize * SEKTOR] ^= 1;
    schreib(&d, &mut m, 8, &muster(2, 8)).unwrap();
    let mut b = [0u8; SEKTOR];
    assert_eq!(
        d.lesen(&mut m, &Xor, 5, &mut b, &mut []),
        Err(Fehler::Manipuliert(5))
    );
    // written over, it is a sector like any other
    schreib(&d, &mut m, 5, &muster(3, 1)).unwrap();
    d.lesen(&mut m, &Xor, 5, &mut b, &mut []).unwrap();
}

/// What a logical sector may read as.
#[derive(Clone)]
enum Darf {
    /// one of these
    Eines(Vec<Sektor>),
    /// anything, or nothing at all: written as new and not flushed yet (then what was written last), or lost in a
    /// cut (then empty)
    Alles(Vec<Sektor>),
}

/// The model of [`neue_sektoren_gefaehrden_keinen_anderen`]: the disk, and what each sector may read as.
struct Modell {
    d: Integritaet,
    m: Cache,
    stand: Stand<[Fach; 2]>,
    darf: Vec<Darf>,
    unlesbar: usize,
}

impl Modell {
    fn frisch() -> Modell {
        let d = segment();
        let darf = vec![Darf::Eines(vec![[0; SEKTOR]]); d.sektoren() as usize];
        Modell {
            d,
            m: Cache::neu(SEG),
            stand: Stand::neu([Fach::default(); 2]),
            darf,
            unlesbar: 0,
        }
    }

    /// One write, as new sectors or over what is there; `false`: the power went in the middle.
    fn schreiben(&mut self, neu: bool, lba: u64, data: &[u8], platz: usize) -> bool {
        let mut z = vec![0xEE; platz];
        let (d, m, stand) = (&self.d, &mut self.m, &mut self.stand);
        let ganz = match neu {
            true => d.schreiben_neu(m, &Xor, lba, data, &mut z, stand),
            false => d.schreiben(m, &Xor, lba, data, &mut z, stand),
        }
        .is_ok();
        for (i, s) in data.chunks_exact(SEKTOR).enumerate() {
            let s: Sektor = s.try_into().unwrap();
            let e = &mut self.darf[lba as usize + i];
            *e = match e {
                Darf::Eines(v) if !neu => Darf::Eines([v.as_slice(), &[s]].concat()),
                // flushed by the write itself before it went over it
                Darf::Alles(v) if !neu && ganz && !v.is_empty() => Darf::Eines(vec![v[0], s]),
                _ => Darf::Alles(vec![s]),
            };
        }
        ganz
    }

    fn sichern(&mut self) -> bool {
        if self.m.sichern().is_err() {
            return false;
        }
        self.stand.gesichert();
        for e in &mut self.darf {
            let (Darf::Eines(v) | Darf::Alles(v)) = &*e;
            if let Some(s) = v.last() {
                *e = Darf::Eines(vec![*s]);
            }
        }
        true
    }

    /// Looks at every state the medium can be in, then starts again with one of them.
    fn abbruch(&mut self, zufall: &mut Zufall) {
        for (l, e) in (0u64..).zip(&self.darf) {
            let Darf::Eines(v) = e else { continue };
            for a in self.m.alle(daten_sektor(l)) {
                for b in self.m.alle(marken_sektor(l)) {
                    let mut buf = [0u8; SEKTOR];
                    let mut paar = Paar(daten_sektor(l), a, b);
                    let r = self.d.lesen(&mut paar, &Xor, l, &mut buf, &mut []);
                    assert!(r.is_ok() && v.contains(&buf), "sector {l}: {r:?}");
                }
            }
        }
        self.m.abbruch(&mut |n| zufall.bis(n));
        self.stand = Stand::neu([Fach::default(); 2]);
        for l in 0..self.d.sektoren() {
            let mut b = [0u8; SEKTOR];
            let r = self.d.lesen(&mut self.m, &Xor, l, &mut b, &mut []);
            self.unlesbar += r.is_err() as usize;
            self.darf[l as usize] = match r {
                Ok(()) => Darf::Eines(vec![b]),
                Err(_) => Darf::Alles(Vec::new()),
            };
        }
    }
}

/// New sectors go out without a flush: a cut may leave them unreadable, but none of their neighbours, and after
/// the file system's flush each reads as it was written – also one that a cut before had left unreadable.
#[test]
fn neue_sektoren_gefaehrden_keinen_anderen() {
    let (mut unlesbar, mut abbrueche) = (0, 0);
    for lauf in 0..100u64 {
        let mut zufall = Zufall(lauf * 0x9E37_79B9 + 7);
        let mut w = Modell::frisch();
        let n = w.d.sektoren();
        for schritt in 0..40u64 {
            if w.m.strom.is_none() && zufall.bis(4) == 0 {
                w.m.strom = Some(zufall.bis(60));
            }
            let weiter = match zufall.bis(6) {
                0 => w.sichern(),
                k => {
                    let lba = zufall.bis(n as usize) as u64;
                    let len = 1 + zufall.bis((n - lba) as usize) as u64;
                    let data = muster(lauf * 41 + schritt * 977 + 1, len as usize);
                    // room for all of it, or for one group at a time
                    let platz = [platz_schreiben(lba, len), PLATZ_MIN][zufall.bis(2)];
                    w.schreiben(k < 4, lba, &data, platz)
                }
            };
            if !weiter {
                w.abbruch(&mut zufall);
                abbrueche += 1;
            }
        }
        // everything written once more as new and flushed: all of it reads
        w.m.strom = None;
        let data = muster(lauf, n as usize);
        assert!(w.schreiben(true, 0, &data, PLATZ_MIN) && w.sichern());
        let mut b = vec![0u8; data.len()];
        w.d.lesen(&mut w.m, &Xor, 0, &mut b, &mut []).unwrap();
        assert!(b == data);
        unlesbar += w.unlesbar;
    }
    // (the model would prove little if no cut had hit new sectors)
    assert!(abbrueche > 200 && unlesbar > 200, "{abbrueche} {unlesbar}");
}
