use super::*;
use aes::cipher::{generic_array::GenericArray, KeyInit};
use xts_mode::{get_tweak_default, Xts128};

/// Numbers without order, always the same ones.
struct Zufall(u64);
impl Zufall {
    fn zahl(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| (self.zahl() >> 24) as u8).collect()
    }
}

fn weich(key: &[u8]) -> Xts128<aes::Aes256> {
    let teil = |k: &[u8]| aes::Aes256::new(GenericArray::from_slice(k));
    Xts128::new(teil(&key[..32]), teil(&key[32..]))
}

/// The computer of the test lacks the instructions (`da` says it has them: then the known answer failed).
fn fehlt(was: &str, da: bool) {
    assert!(!da, "{was}: the processor has it, the known answer does not come out");
    println!("NICHT GEPRUEFT: {was} fehlt auf diesem Rechner");
}

#[test]
fn xts_gives_what_the_reviewed_software_gives() {
    let mut z = Zufall(0x9e37_79b9_7f4a_7c15);
    for runde in 0..200 {
        let key: [u8; 64] = z.bytes(64).try_into().unwrap();
        let Some(ni) = Xts::neu(&key) else { return fehlt("AES-NI", faehigkeiten().0) };
        let sektoren = 1 + (z.zahl() % 40) as usize;
        // small numbers, numbers with the offset of the checksums, the end of the range
        let nummer = [z.zahl() % 1000, (1 << 62) + z.zahl() % 100_000, z.zahl(), u64::MAX - sektoren as u64][runde % 4];
        let klar = z.bytes(sektoren * SEKTOR);
        let (mut a, mut b) = (klar.clone(), klar.clone());
        ni.verschluesseln(nummer, &mut a);
        weich(&key).encrypt_area(&mut b, SEKTOR, u128::from(nummer), get_tweak_default);
        assert!(a == b, "encrypt, round {runde}, {sektoren} sectors from {nummer}");
        ni.entschluesseln(nummer, &mut a);
        weich(&key).decrypt_area(&mut b, SEKTOR, u128::from(nummer), get_tweak_default);
        assert!(a == klar && b == klar, "decrypt, round {runde}");
    }
}

#[test]
fn sha256_gives_what_the_reviewed_software_gives() {
    let Some(ni) = sha256() else { return fehlt("SHA", faehigkeiten().1) };
    let mut z = Zufall(0x2545_f491_4f6c_dd1d);
    for runde in 0..300 {
        let mut a: [u32; 8] = core::array::from_fn(|_| z.zahl() as u32);
        let mut b = a;
        let bloecke = (z.zahl() % 20) as usize;
        let daten = z.bytes(bloecke * 64);
        ni(&mut a, &daten);
        let bloecke: Vec<_> = daten.chunks_exact(64).map(|c| *GenericArray::from_slice(c)).collect();
        sha2::compress256(&mut b, &bloecke);
        assert_eq!(a, b, "round {runde}, {} blocks", daten.len() / 64);
    }
}

#[test]
fn the_known_answers_are_the_ones_of_the_reviewed_software() {
    let mut s = [0u8; SEKTOR];
    weich(&probe::SCHLUESSEL).encrypt_area(&mut s, SEKTOR, u128::from(probe::NUMMER), get_tweak_default);
    assert_eq!((s[..16].to_vec(), s[SEKTOR - 16..].to_vec()), (probe::ANFANG.to_vec(), probe::ENDE.to_vec()));
    if faehigkeiten().0 {
        assert!(Xts::gerechnet(&probe::SCHLUESSEL).stimmt());
        let mut anders = probe::SCHLUESSEL;
        anders[40] ^= 1;
        assert!(!Xts::gerechnet(&anders).stimmt(), "a wrong tweak key is noticed");
    }
}

#[test]
fn the_keys_are_wiped() {
    let Some(mut x) = Xts::neu(&[7; 64]) else { return fehlt("AES-NI", faehigkeiten().0) };
    assert!(x.hin.iter().flatten().any(|b| *b != 0));
    [&mut x.hin, &mut x.her, &mut x.tweak].into_iter().for_each(wischen);
    assert!([x.hin, x.her, x.tweak].iter().flatten().flatten().all(|b| *b == 0));
}

/// Not a check: how much one core does here, beside the software of the same crates (which may use the
/// instructions on this computer, not in the kernel).
#[test]
fn how_fast() {
    const MIB: usize = 32;
    let mut daten = vec![1u8; MIB << 20];
    let mut messen = |was: &str, f: &mut dyn FnMut(&mut [u8])| {
        let zeit = |daten: &mut [u8], f: &mut dyn FnMut(&mut [u8])| {
            let t = std::time::Instant::now();
            f(daten);
            t.elapsed().as_secs_f64()
        };
        let beste = (0..5).map(|_| zeit(&mut daten, f)).fold(f64::MAX, f64::min);
        println!("{was}: {:.0} MB/s", MIB as f64 * 1.048_576 / beste);
    };
    if let Some(x) = Xts::neu(&[3; 64]) {
        messen("AES-256-XTS", &mut |d| x.verschluesseln(0, d));
        messen("AES-256-XTS back", &mut |d| x.entschluesseln(0, d));
    }
    messen("AES-256-XTS, crates", &mut |d| weich(&[3; 64]).encrypt_area(d, SEKTOR, 0, get_tweak_default));
    let mut z = ANFANG;
    if let Some(f) = sha256() {
        messen("SHA-256", &mut |d| f(&mut z, d));
    }
    messen("SHA-256, crates", &mut |d| d.chunks_exact(64).for_each(|c| sha2::compress256(&mut z, &[*GenericArray::from_slice(c)])));
}
