//! P3.6: the encrypted data partition with a checksum per block (`ultar-integritaet`, the default).
mod common;
use common::*;
use std::os::unix::fs::FileExt;
use std::path::Path;
use ultar_installer_ui::engine::{write, Plan};
use ultar_installer_ui::wizard::Step;
use ultar_integritaet::{daten_sektor, Fehler, Integritaet, Platte};
use ultar_slots::install::Fill;

/// The target opened for reading and writing (the engine's own `open_write` is private on purpose).
fn rw(p: &Path) -> std::fs::File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(p)
        .unwrap()
}

const PASS: &str = "ein-langes-datenpasswort";

struct Seg<'a>(&'a mut std::fs::File, u64);

impl Platte for Seg<'_> {
    fn lesen(&mut self, s: u64, b: &mut [u8]) -> Result<(), ultar_integritaet::Plattenfehler> {
        self.0
            .read_exact_at(b, self.1 + s * 512)
            .map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn schreiben(&mut self, s: u64, b: &[u8]) -> Result<(), ultar_integritaet::Plattenfehler> {
        self.0
            .write_all_at(b, self.1 + s * 512)
            .map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn sichern(&mut self) -> Result<(), ultar_integritaet::Plattenfehler> {
        Ok(())
    }
}

/// Installs `src` onto `tgt` encrypted with a passphrase; the plan as written.
fn install_encrypted(src: &Path, tgt: &Path) -> Plan {
    use ultar_installer_ui::secret::Secret;
    use ultar_installer_ui::wizard::Encryption;
    let mut w = wizard_at(src, vec![disk_info(tgt, "Disk")], Step::Summary);
    w.encryption = Encryption::Passphrase;
    w.secrets.passphrase = [Secret::new(PASS), Secret::new(PASS)];
    w.replan();
    w.erase_confirmed = true;
    let (confirm, mut plan) = w.confirm_install().expect("confirm");
    assert!(plan.integrity, "checksums are the default");
    plan.luks = ultar_luks::Params::TEST;
    write::execute(&plan, &confirm, &mut |_d: u64, _t: u64| {}).unwrap();
    plan
}

/// Opens the data partition of `plan` on `dst`: start of the segment, its checksums, its cipher.
fn open(dst: &mut std::fs::File, plan: &Plan) -> (u64, Integritaet, ultar_luks::Sectors) {
    let data = plan.layout.iter().find(|t| t.name == "ultar-data").unwrap();
    let mut meta = vec![0u8; ultar_luks::DATA_OFFSET as usize];
    dst.read_exact_at(&mut meta, data.first * 512).unwrap();
    let opened = ultar_luks::open_bytes(&meta, PASS.as_bytes()).expect("opens");
    let base = data.first * 512 + opened.offset;
    let mut head = [0u8; 512];
    dst.read_exact_at(&mut head, base).unwrap();
    let integ = ultar_luks::pruefsumme::oeffnen(&opened.key, &head).expect("valid head");
    (base, integ, ultar_luks::Sectors::from_key(&opened.key))
}

#[test]
fn installs_encrypted_data_with_a_checksum_per_block() {
    let dir = scratch("luks-integ");
    let src = medium(&dir);
    let tgt = used_target(&dir, 300 * MIB);
    let plan = install_encrypted(&src, &tgt);
    let Fill::Copy((f, l)) = plan
        .layout
        .iter()
        .find(|t| t.name == "ultar-data")
        .unwrap()
        .fill
    else {
        panic!("data is copied")
    };
    let mut dst = rw(&tgt);
    let (base, integ, xts) = open(&mut dst, &plan);
    let x = ultar_luks::pruefsumme::Xts(&xts);
    // every copied sector reads through its mark and gives back the medium's data partition byte
    // for byte (the ext4 path through the marks: `tests/grow.rs`); the disk holds ciphertext
    let mut back = vec![0u8; ((l - f + 1) * 512) as usize];
    integ
        .lesen(&mut Seg(&mut dst, base), &x, 0, &mut back, &mut [])
        .expect("reads through the marks");
    let mut want = vec![0u8; back.len()];
    std::fs::File::open(&src)
        .unwrap()
        .read_exact_at(&mut want, f * 512)
        .unwrap();
    assert!(back == want, "the medium's data behind the marks");
    let mut raw = vec![0u8; 512];
    dst.read_exact_at(&mut raw, base + daten_sektor(2) * 512)
        .unwrap();
    assert!(raw[..] != back[1024..1536], "the disk holds ciphertext");
    // one byte of a data sector on the disk: that sector is refused
    let at = base + daten_sektor(300) * 512 + 7;
    let mut b = [0u8; 1];
    dst.read_exact_at(&mut b, at).unwrap();
    dst.write_all_at(&[b[0] ^ 0x40], at).unwrap();
    let mut one = vec![0u8; 512];
    let r = integ.lesen(&mut Seg(&mut dst, base), &x, 300, &mut one, &mut []);
    assert_eq!(r, Err(Fehler::Manipuliert(300)));
    std::fs::remove_dir_all(dir).unwrap();
}
