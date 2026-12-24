use super::*;

mod stromausfall;

/// A disk in memory that counts its accesses and can stop before a write (power cut).
struct Mem {
    s: Vec<u8>,
    reads: usize,
    writes: usize,
    flushes: usize,
    /// writes left before the power goes (None: never)
    strom: Option<usize>,
}

impl Mem {
    fn new(sektoren: u64) -> Mem {
        Mem {
            s: vec![0; sektoren as usize * SEKTOR],
            reads: 0,
            writes: 0,
            flushes: 0,
            strom: None,
        }
    }
}

impl Platte for Mem {
    fn lesen(&mut self, sektor: u64, buf: &mut [u8]) -> Result<(), Plattenfehler> {
        self.reads += 1;
        let a = sektor as usize * SEKTOR;
        buf.copy_from_slice(self.s.get(a..a + buf.len()).ok_or(Plattenfehler)?);
        Ok(())
    }
    fn schreiben(&mut self, sektor: u64, buf: &[u8]) -> Result<(), Plattenfehler> {
        if let Some(n) = self.strom.as_mut() {
            if *n == 0 {
                return Err(Plattenfehler);
            }
            *n -= 1;
        }
        self.writes += 1;
        let a = sektor as usize * SEKTOR;
        self.s
            .get_mut(a..a + buf.len())
            .ok_or(Plattenfehler)?
            .copy_from_slice(buf);
        Ok(())
    }
    fn sichern(&mut self) -> Result<(), Plattenfehler> {
        if self.strom == Some(0) {
            return Err(Plattenfehler);
        }
        self.flushes += 1;
        Ok(())
    }
}

/// One write with the full scratch, as right after opening the segment (nothing known).
fn schreib(d: &Integritaet, m: &mut Mem, lba: u64, data: &[u8]) -> Result<(), Fehler> {
    let mut z = vec![0u8; platz_schreiben(lba, (data.len() / SEKTOR) as u64)];
    d.schreiben(m, &Xor, lba, data, &mut z, &mut Stand::neu([]))
}

/// A stand-in cipher: XOR with a byte that depends on the sector number (enough to see that the
/// tweak is the logical number and that the disk holds no plain text).
struct Xor;
impl Chiffre for Xor {
    fn verschluesseln(&self, lba: u64, buf: &mut [u8]) {
        for (i, s) in buf.chunks_mut(SEKTOR).enumerate() {
            let k = (lba + i as u64) as u8 ^ 0xA5 ^ (lba >> 56) as u8;
            s.iter_mut().for_each(|b| *b ^= k);
        }
    }
    fn entschluesseln(&self, lba: u64, buf: &mut [u8]) {
        self.verschluesseln(lba, buf)
    }
}

const PHYS: u64 = 1 + 4 * GRUPPE + 5; // four groups and a rest that stays unused

fn neu() -> (Mem, Integritaet) {
    let k = Schluessel::ableiten(&[7u8; 64]);
    let n = nutzbar(PHYS);
    let mut m = Mem::new(PHYS);
    m.schreiben(0, &kopf(&k, n)).unwrap();
    (m, Integritaet::neu(k, n))
}

fn muster(lba: u64, n: usize) -> Vec<u8> {
    (0..n * SEKTOR)
        .map(|i| (lba as usize * 31 + i * 7) as u8)
        .collect()
}

#[test]
fn aufbau_und_nutzbare_sektoren() {
    assert_eq!(daten_sektor(0), 1);
    assert_eq!(daten_sektor(15), 16);
    assert_eq!(marken_sektor(15), 17);
    assert_eq!(daten_sektor(16), 18);
    assert_eq!(marken_sektor(16), 34);
    assert_eq!(nutzbar(0), 0);
    assert_eq!(nutzbar(2), 0);
    assert_eq!(nutzbar(GRUPPE), 0);
    assert_eq!(nutzbar(1 + GRUPPE), 16);
    assert_eq!(nutzbar(PHYS), 4 * 16);
    // overhead: one sector in 17
    let n = 1 << 21;
    let anteil = (n - nutzbar(n)) as f64 / n as f64;
    assert!((0.058..0.06).contains(&anteil), "{anteil}");
    // every logical sector inside the segment, data and marks never on the same place
    for l in 0..nutzbar(PHYS) {
        assert!(daten_sektor(l) < PHYS && marken_sektor(l) < PHYS);
        assert_ne!(daten_sektor(l), marken_sektor(l));
        assert!(!daten_sektor(l).is_multiple_of(GRUPPE), "{l}");
    }
}

#[test]
fn kopf_nur_mit_dem_schluessel() {
    let k = Schluessel::ableiten(&[7u8; 64]);
    let s = kopf(&k, 1234);
    assert_eq!(kopf_pruefen(&k, &s).map(|x| x.logisch), Some(1234));
    assert!(hat_kennung(&s));
    assert_eq!(kopf_pruefen(&Schluessel::ableiten(&[8u8; 64]), &s), None);
    let mut t = s;
    t[17] ^= 1; // another size
    assert_eq!(kopf_pruefen(&k, &t), None);
    let mut t = s;
    t[0] = b'X';
    assert!(!hat_kennung(&t));
    assert_eq!(kopf_pruefen(&k, &t), None);
}

#[test]
fn schreiben_und_lesen_ueber_gruppengrenzen() {
    let (mut m, d) = neu();
    let n = d.sektoren();
    // never written: zeros
    let mut b = vec![1u8; 3 * SEKTOR];
    d.lesen(&mut m, &Xor, 10, &mut b, &mut []).unwrap();
    assert!(b.iter().all(|x| *x == 0));
    for (lba, len) in [(0u64, 1usize), (14, 5), (30, 20), (n - 4, 4)] {
        let data = muster(lba, len);
        schreib(&d, &mut m, lba, &data).unwrap();
        let mut back = vec![0u8; data.len()];
        d.lesen(&mut m, &Xor, lba, &mut back, &mut []).unwrap();
        assert_eq!(back, data, "{lba}+{len}");
        // the disk holds no plain text of what was written
        assert!(!m.s.windows(SEKTOR).any(|w| w == &data[..SEKTOR]));
    }
    // outside, partial sectors, small scratch
    let mut b = vec![0u8; SEKTOR];
    assert_eq!(
        d.lesen(&mut m, &Xor, n, &mut b, &mut []),
        Err(Fehler::Ausserhalb)
    );
    assert_eq!(
        d.lesen(&mut m, &Xor, 0, &mut b[..100], &mut []),
        Err(Fehler::Ausserhalb)
    );
    let mut z = vec![0u8; PLATZ_MIN - 1];
    assert_eq!(
        d.schreiben(&mut m, &Xor, 0, &b, &mut z, &mut Stand::neu([])),
        Err(Fehler::Zwischenspeicher)
    );
}

#[test]
fn geaenderte_daten_und_marken_werden_erkannt() {
    let (mut m, d) = neu();
    let data = muster(20, 4);
    schreib(&d, &mut m, 20, &data).unwrap();
    // one bit of a data sector on the disk
    let a = daten_sektor(22) as usize * SEKTOR + 100;
    m.s[a] ^= 0x10;
    let mut b = vec![0u8; 4 * SEKTOR];
    assert_eq!(
        d.lesen(&mut m, &Xor, 20, &mut b, &mut []),
        Err(Fehler::Manipuliert(22))
    );
    m.s[a] ^= 0x10;
    d.lesen(&mut m, &Xor, 20, &mut b, &mut []).unwrap();
    // one bit of its mark
    let e = marken_sektor(21) as usize * SEKTOR + (21 % JE_GRUPPE) as usize * EINTRAG + 3;
    m.s[e] ^= 1;
    m.s[e + MARKE] ^= 1;
    assert_eq!(
        d.lesen(&mut m, &Xor, 20, &mut b, &mut []),
        Err(Fehler::Manipuliert(21))
    );
    m.s[e] ^= 1;
    m.s[e + MARKE] ^= 1;
    // a sector moved to another place (same content, other number)
    let (von, nach) = (
        daten_sektor(20) as usize * SEKTOR,
        daten_sektor(23) as usize * SEKTOR,
    );
    let s: Vec<u8> = m.s[von..von + SEKTOR].to_vec();
    m.s[nach..nach + SEKTOR].copy_from_slice(&s);
    assert_eq!(
        d.lesen(&mut m, &Xor, 20, &mut b, &mut []),
        Err(Fehler::Manipuliert(23))
    );
    // another key never reads it
    let fremd = Integritaet::neu(Schluessel::ableiten(&[9u8; 64]), d.sektoren());
    assert!(matches!(
        fremd.lesen(&mut m, &Xor, 20, &mut b[..SEKTOR], &mut []),
        Err(Fehler::Manipuliert(20))
    ));
}

#[test]
fn stromausfall_zwischen_marke_und_daten_laesst_den_alten_stand_lesbar() {
    let (mut m, d) = neu();
    let alt = muster(5, 1);
    schreib(&d, &mut m, 5, &alt).unwrap();
    // the mark sector goes out, the data does not
    m.strom = Some(1);
    assert_eq!(schreib(&d, &mut m, 5, &muster(99, 1)), Err(Fehler::Platte));
    m.strom = None;
    let mut b = vec![0u8; SEKTOR];
    d.lesen(&mut m, &Xor, 5, &mut b, &mut []).unwrap();
    assert_eq!(b, alt, "old content still readable");
    // the next write is normal again
    let neu_ = muster(42, 1);
    schreib(&d, &mut m, 5, &neu_).unwrap();
    d.lesen(&mut m, &Xor, 5, &mut b, &mut []).unwrap();
    assert_eq!(b, neu_);
}

#[test]
fn ein_aelterer_stand_als_der_vorige_wird_erkannt() {
    let (mut m, d) = neu();
    let stand = |i: u64| muster(100 + i, 1);
    schreib(&d, &mut m, 7, &stand(0)).unwrap();
    let a = daten_sektor(7) as usize * SEKTOR;
    let erster: Vec<u8> = m.s[a..a + SEKTOR].to_vec();
    schreib(&d, &mut m, 7, &stand(1)).unwrap();
    schreib(&d, &mut m, 7, &stand(2)).unwrap();
    // the data sector put back two writes: refused
    m.s[a..a + SEKTOR].copy_from_slice(&erster);
    let mut b = vec![0u8; SEKTOR];
    assert_eq!(
        d.lesen(&mut m, &Xor, 7, &mut b, &mut []),
        Err(Fehler::Manipuliert(7))
    );
}

#[test]
fn geleerte_marke_liest_nullen_nicht_fremden_inhalt() {
    let (mut m, d) = neu();
    schreib(&d, &mut m, 3, &muster(3, 1)).unwrap();
    let e = marken_sektor(3) as usize * SEKTOR + 3 * EINTRAG;
    m.s[e..e + EINTRAG].fill(0);
    let mut b = vec![1u8; SEKTOR];
    d.lesen(&mut m, &Xor, 3, &mut b, &mut []).unwrap();
    assert!(
        b.iter().all(|x| *x == 0),
        "an emptied entry reads as an empty sector"
    );
}

#[test]
fn kosten_je_gruppe() {
    let (mut m, d) = neu();
    let data = muster(0, 16);
    m.reads = 0;
    m.writes = 0;
    schreib(&d, &mut m, 0, &data).unwrap();
    // one group: read it, one write of the data, one of the mark sector
    assert_eq!((m.reads, m.writes), (1, 2));
    let mut b = vec![0u8; data.len()];
    m.reads = 0;
    d.lesen(&mut m, &Xor, 0, &mut b, &mut []).unwrap();
    assert_eq!(m.reads, 2);
}

/// The marks on the disk do not depend on how HMAC is computed: one mark made with Python's `hmac`.
#[test]
fn marke_wie_hmac_sha256_von_aussen() {
    let ct: Vec<u8> = (0..SEKTOR).map(|i| (i * 7) as u8).collect();
    let k = Schluessel::ableiten(&[7u8; 64]);
    let hex: String = k
        .marke(12345, &ct)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, "2b9155ff0a25e51947e809dcfd6edd6b");
}

const GROSS: u64 = 1 + 40 * GRUPPE;

fn gross() -> (Mem, Integritaet) {
    let k = Schluessel::ableiten(&[7u8; 64]);
    (Mem::new(GROSS), Integritaet::neu(k, nutzbar(GROSS)))
}

/// Reading and writing in one piece gives the same disk and the same content as group by group, for
/// every start in a group, lengths beyond one window, and any scratch size.
#[test]
fn am_stueck_wie_je_gruppe() {
    let (mut a, d) = gross();
    let (mut b, _) = gross();
    for (r, (lba, n)) in (0..JE_GRUPPE)
        .flat_map(|s| [(s, 1u64), (s, 16), (s, 33), (s + 100, 300), (s, 600)])
        .enumerate()
    {
        let data = muster(lba + r as u64, n as usize);
        let mut z = vec![0u8; PLATZ_MIN];
        d.schreiben(&mut a, &Xor, lba, &data, &mut z, &mut Stand::neu([]))
            .unwrap();
        schreib(&d, &mut b, lba, &data).unwrap();
        assert!(a.s == b.s, "disk differs after {lba}+{n}");
        for platz in [0, 511, GRUPPE as usize * SEKTOR, platz_lesen(lba, n)] {
            let mut back = vec![0u8; data.len()];
            d.lesen(&mut b, &Xor, lba, &mut back, &mut vec![0u8; platz])
                .unwrap();
            assert!(back == data, "{lba}+{n} scratch {platz}");
        }
    }
}

#[test]
fn am_stueck_erkennt_jede_aenderung() {
    let (mut m, d) = gross();
    let (lba, n) = (5u64, 300u64);
    let data = muster(lba, n as usize);
    schreib(&d, &mut m, lba, &data).unwrap();
    let mut b = vec![0u8; data.len()];
    let mut z = vec![0u8; platz_lesen(lba, n)];
    for l in lba..lba + n {
        let a = daten_sektor(l) as usize * SEKTOR + (l as usize * 13) % SEKTOR;
        m.s[a] ^= 1;
        assert_eq!(
            d.lesen(&mut m, &Xor, lba, &mut b, &mut z),
            Err(Fehler::Manipuliert(l))
        );
        m.s[a] ^= 1;
    }
    d.lesen(&mut m, &Xor, lba, &mut b, &mut z).unwrap();
    assert!(b == data);
}

/// The power goes before every single write of an overwrite in one piece: each sector still reads as
/// its old or its new content (marks, flush, data).
#[test]
fn stromausfall_an_jeder_stelle_am_stueck() {
    let (lba, n) = (5u64, 60u64);
    let (alt, neu_) = (muster(1, n as usize), muster(2, n as usize));
    let mut fenster = vec![0u8; platz_lesen(lba, n)];
    let mut abbrueche = 0;
    for stelle in 0.. {
        let (mut m, d) = gross();
        schreib(&d, &mut m, lba, &alt).unwrap();
        m.strom = Some(stelle);
        let fertig = schreib(&d, &mut m, lba, &neu_).is_ok();
        m.strom = None;
        let mut b = vec![0u8; alt.len()];
        d.lesen(&mut m, &Xor, lba, &mut b, &mut fenster).unwrap();
        for (i, s) in b.chunks(SEKTOR).enumerate() {
            let r = i * SEKTOR..(i + 1) * SEKTOR;
            let ganz = s == &alt[r.clone()] || s == &neu_[r];
            assert!(ganz, "cut {stelle}, sector {i}");
        }
        if fertig {
            assert!(b == neu_);
            break;
        }
        abbrueche += 1;
    }
    assert_eq!(abbrueche, 5 + 1, "five mark sectors, the data in one piece");
}

/// Zählt, wie oft die Platte etwas zu tun bekommt: je Stückliste einmal.
struct Zusammen {
    m: Mem,
    listen: Vec<usize>,
}

impl Platte for Zusammen {
    fn lesen(&mut self, sektor: u64, buf: &mut [u8]) -> Result<(), Plattenfehler> {
        self.m.lesen(sektor, buf)
    }
    fn schreiben(&mut self, sektor: u64, buf: &[u8]) -> Result<(), Plattenfehler> {
        self.m.schreiben(sektor, buf)
    }
    fn schreiben_viele(&mut self, stuecke: &[(u64, &[u8])]) -> Result<(), Plattenfehler> {
        self.listen.push(stuecke.len());
        // the order among them is free: the last first
        stuecke
            .iter()
            .rev()
            .try_for_each(|(s, b)| self.m.schreiben(*s, b))
    }
    fn sichern(&mut self) -> Result<(), Plattenfehler> {
        self.m.sichern()
    }
}

#[test]
fn marken_gehen_zusammen_auf_den_weg() {
    let (m, d) = gross();
    let mut p = Zusammen {
        m,
        listen: Vec::new(),
    };
    let n = 40 * JE_GRUPPE;
    let data = muster(0, n as usize);
    let mut stand = Stand::neu([Fach::default(); 4]);
    let mut z = vec![0u8; platz_schreiben(0, n)];
    d.schreiben(&mut p, &Xor, 0, &data, &mut z, &mut stand)
        .unwrap();
    // never written: the data in one piece, then the 40 mark sectors in two lists instead of 40 commands
    assert_eq!(p.listen, [1, ZUGLEICH, 40 - ZUGLEICH]);
    let mut b = vec![0u8; data.len()];
    d.lesen(&mut p, &Xor, 0, &mut b, &mut []).unwrap();
    assert!(b == data);
}

#[test]
fn kosten_am_stueck() {
    let (mut m, d) = gross();
    let n = 15 * JE_GRUPPE;
    let data = muster(0, n as usize);
    schreib(&d, &mut m, 0, &data).unwrap();
    // never written: the old marks in one read, the data in one write, flush, the marks one by one
    assert_eq!((m.reads, m.writes, m.flushes), (1, 16, 1));
    // written over by one who knows the groups: the marks, flush, the data in one write
    let mut stand = Stand::neu([Fach::default(); 4]);
    let mut z = vec![0u8; platz_schreiben(0, n)];
    let mut noch_einmal = |m: &mut Mem| d.schreiben(m, &Xor, 0, &data, &mut z, &mut stand).unwrap();
    noch_einmal(&mut m);
    (m.reads, m.writes, m.flushes) = (0, 0, 0);
    noch_einmal(&mut m);
    // one more flush: the data of the write before may still be on its way
    assert_eq!((m.reads, m.writes, m.flushes), (1, 16, 2));
    m.reads = 0;
    let mut b = vec![0u8; data.len()];
    d.lesen(&mut m, &Xor, 0, &mut b, &mut vec![0u8; platz_lesen(0, n)])
        .unwrap();
    assert_eq!(m.reads, 1, "30 without the window");
    // the scratch is bounded however long the access is
    assert_eq!(platz_lesen(0, 1 << 20), 120 * 17 * SEKTOR);
    assert_eq!(platz_schreiben(3, 8), PLATZ_MIN);
    assert_eq!(platz_schreiben(12, 8), 2 * PLATZ_MIN);
}

/// New sectors in whole groups: one write of data and marks together, nothing read, no flush. At the edges the
/// groups that keep a sector are read first.
#[test]
fn kosten_neuer_sektoren() {
    let (mut m, d) = gross();
    let mut stand = Stand::neu([Fach::default(); 4]);
    let mut z = vec![0xEE; platz_schreiben(0, 40 * JE_GRUPPE)];
    let mut neu = |m: &mut Mem, lba: u64, n: u64| {
        let data = muster(lba, n as usize);
        (m.reads, m.writes, m.flushes) = (0, 0, 0);
        d.schreiben_neu(m, &Xor, lba, &data, &mut z, &mut stand)
            .unwrap();
        let kosten = (m.reads, m.writes, m.flushes);
        let mut b = vec![0u8; data.len()];
        d.lesen(m, &Xor, lba, &mut b, &mut []).unwrap();
        assert!(b == data);
        kosten
    };
    assert_eq!(neu(&mut m, 0, 20 * JE_GRUPPE), (0, 1, 0));
    // eight sectors into a group and eight out of one: both read, the last mark sector apart from the data
    assert_eq!(neu(&mut m, 8, 10 * JE_GRUPPE), (2, 2, 0));
    // nobody knows the last group yet
    assert_eq!(neu(&mut m, 39 * JE_GRUPPE, 8), (1, 2, 0));
    // and the sectors beside them are as they were
    let mut b = vec![0u8; 8 * SEKTOR];
    d.lesen(&mut m, &Xor, 0, &mut b, &mut []).unwrap();
    assert_eq!(b, muster(0, 8));
}

/// Head and marks taken away and the data sectors pushed together as in a segment without checksums:
/// nothing of it decrypts there.
#[test]
fn ohne_marken_ist_der_inhalt_nicht_lesbar() {
    let (mut m, d) = neu();
    let data = muster(0, 40);
    schreib(&d, &mut m, 0, &data).unwrap();
    for l in 0..40u64 {
        let mut s = vec![0u8; SEKTOR];
        m.lesen(daten_sektor(l), &mut s).unwrap();
        Xor.entschluesseln(l, &mut s);
        assert_ne!(s, data[l as usize * SEKTOR..][..SEKTOR], "sector {l}");
    }
    // the tweaks of a segment with checksums lie beyond every sector number of one without
    assert!(VERSATZ > (1 << 61) && VERSATZ.checked_add(1 << 61).is_some());
}

/// A segment of version 1 (tweak = sector number) is still read and written; other versions are not.
#[test]
fn fassung_1_wird_weiter_gelesen() {
    let k = Schluessel::ableiten(&[7u8; 64]);
    let alt = kopf_pruefen(&k, &kopf_fassung(&k, 64, 1)).unwrap();
    assert_eq!((alt.logisch, alt.versatz), (64, 0));
    assert_eq!(kopf_pruefen(&k, &kopf(&k, 64)).unwrap().versatz, VERSATZ);
    assert_eq!(kopf_pruefen(&k, &kopf_fassung(&k, 64, 3)), None);
    let d = Integritaet::oeffnen(k, alt);
    let mut m = Mem::new(PHYS);
    let data = muster(9, 2);
    schreib(&d, &mut m, 9, &data).unwrap();
    let mut roh = vec![0u8; SEKTOR];
    m.lesen(daten_sektor(9), &mut roh).unwrap();
    Xor.entschluesseln(9, &mut roh);
    assert_eq!(roh, data[..SEKTOR]);
    let mut b = vec![0u8; data.len()];
    d.lesen(&mut m, &Xor, 9, &mut b, &mut []).unwrap();
    assert_eq!(b, data);
}

/// Eine gebrauchte Platte: an der Stelle der Marken steht, was früher dort lag. Jedes Muster, auch „erste
/// Hälfte leer, zweite nicht“ und umgekehrt, zählt als schon beschrieben, und die neuen Daten kommen auf die
/// Platte (Installation auf der gebrauchten NVMe des G1, 23.12.2026: „Überprüfung nach dem Schreiben“).
#[test]
fn auf_einer_gebrauchten_platte_kommt_alles_an() {
    let halb = |a: u8, b: u8| [[a; MARKE], [b; MARKE]].concat();
    for (name, eintrag) in [
        ("vorn leer", halb(0, 0x41)),
        ("hinten leer", halb(0x41, 0)),
        ("voll", halb(0x41, 0x42)),
        ("leer", halb(0, 0)),
    ] {
        let (mut m, d) = neu();
        let n = d.sektoren();
        for g in 0..n / JE_GRUPPE {
            let at = marken_sektor(g * JE_GRUPPE) as usize * SEKTOR;
            for e in m.s[at..at + JE_GRUPPE as usize * EINTRAG].chunks_exact_mut(EINTRAG) {
                e.copy_from_slice(&eintrag);
            }
        }
        // am Stück, dann ein Teil einer Gruppe, dann noch einmal über alles
        for (lba, sektoren, start) in [(0, n, 3), (JE_GRUPPE + 2, 3, 50), (0, n, 90)] {
            let data = muster(start, sektoren as usize);
            schreib(&d, &mut m, lba, &data).unwrap();
            let mut back = vec![0u8; data.len()];
            d.lesen(&mut m, &Xor, lba, &mut back, &mut [])
                .unwrap_or_else(|e| panic!("{name}, ab {lba}: {e:?}"));
            assert!(back == data, "{name}, ab {lba}");
        }
    }
}
