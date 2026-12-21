//! P3.6: the encrypted data partition with a checksum per block (`ultar-integritaet`, the default).
mod common;
use common::*;
use std::path::Path;
use ultar_installer_ui::engine::{write, BlockDevice, FileDevice, Plan};
use ultar_installer_ui::wizard::Step;
use ultar_integritaet::{daten_sektor, Fehler, Integritaet, Platte};
use ultar_slots::install::Fill;

const PASS: &str = "ein-langes-datenpasswort";

struct Seg<'a>(&'a mut FileDevice, u64);

impl Platte for Seg<'_> {
    fn lesen(&mut self, s: u64, b: &mut [u8]) -> Result<(), ()> {
        self.0.read_at(self.1 + s * 512, b).map_err(|_| ())
    }
    fn schreiben(&mut self, s: u64, b: &[u8]) -> Result<(), ()> {
        self.0.write_at(self.1 + s * 512, b).map_err(|_| ())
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
fn open(dst: &mut FileDevice, plan: &Plan) -> (u64, Integritaet, ultar_luks::Sectors) {
    let data = plan.layout.iter().find(|t| t.name == "ultar-data").unwrap();
    let mut meta = vec![0u8; ultar_luks::DATA_OFFSET as usize];
    dst.read_at(data.first * 512, &mut meta).unwrap();
    let opened = ultar_luks::open_bytes(&meta, PASS.as_bytes()).expect("opens");
    let base = data.first * 512 + opened.offset;
    let mut head = [0u8; 512];
    dst.read_at(base, &mut head).unwrap();
    let integ = ultar_luks::pruefsumme::oeffnen(&opened.key, &head).expect("valid head");
    (base, integ, ultar_luks::Sectors::from_key(&opened.key))
}

#[test]
fn installs_encrypted_data_with_a_checksum_per_block() {
    let dir = scratch("luks-integ");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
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
    let mut dst = FileDevice::open_write(&tgt).unwrap();
    let (base, integ, xts) = open(&mut dst, &plan);
    let x = ultar_luks::pruefsumme::Xts(&xts);
    // every copied sector reads through its mark; behind them an ext4 (magic 0xEF53 at byte 1080),
    // grown to the usable size; the disk holds ciphertext
    let mut back = vec![0u8; ((l - f + 1) * 512) as usize];
    integ
        .lesen(&mut Seg(&mut dst, base), &x, 0, &mut back)
        .expect("reads through the marks");
    assert_eq!(
        (back[1080], back[1081]),
        (0x53, 0xEF),
        "ext4 behind the marks"
    );
    let mut raw = vec![0u8; 512];
    dst.read_at(base + daten_sektor(2) * 512, &mut raw).unwrap();
    assert!(raw[..] != back[1024..1536], "the disk holds ciphertext");
    // one byte of a data sector on the disk: that sector is refused
    let at = base + daten_sektor(300) * 512 + 7;
    let mut b = [0u8; 1];
    dst.read_at(at, &mut b).unwrap();
    dst.write_at(at, &[b[0] ^ 0x40]).unwrap();
    let mut one = vec![0u8; 512];
    let r = integ.lesen(&mut Seg(&mut dst, base), &x, 300, &mut one);
    assert_eq!(r, Err(Fehler::Manipuliert(300)));
    std::fs::remove_dir_all(dir).unwrap();
}
