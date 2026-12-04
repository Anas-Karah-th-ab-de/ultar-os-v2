//! Packages read in pieces (`open_stream`): the signature gate holds for a payload that is
//! never in memory as a whole, and what is unpacked is what was signed.

use std::path::{Path, PathBuf};
use ultar_pkg::{open_stream, PayloadError, PayloadLimits, StreamLimits};

/// Pieces far smaller than the package: every test payload spans hundreds of them.
const SMALL: StreamLimits = StreamLimits {
    max_package: 4 << 20,
    chunk: 512,
};

struct Env {
    dir: tempfile::TempDir,
    private_key: String,
}

/// Bytes that do not compress (so the packed payload is as large as the files).
fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect()
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let (private_key, public_key) = ultar_pkg::keygen();
    for (keys, key) in [("system", ultar_pkg::keygen().1), ("store", public_key)] {
        std::fs::create_dir_all(dir.path().join(keys)).unwrap();
        std::fs::write(dir.path().join(keys).join("acme.ed25519"), key).unwrap();
    }
    Env { dir, private_key }
}

/// A package of about 300 KiB, signed with `key`.
fn build(e: &Env, key: &str) -> PathBuf {
    let src = e.dir.path().join("src");
    std::fs::create_dir_all(src.join("bin")).unwrap();
    std::fs::write(src.join("bin/engine"), noise(200_000, 7)).unwrap();
    std::fs::write(src.join("data.bin"), noise(100_000, 9)).unwrap();
    let manifest = e.dir.path().join("manifest.toml");
    let text = "id = \"acme.browser\"\nname = \"Browser\"\nversion = \"1.0\"\nkind = \"data\"\n";
    std::fs::write(&manifest, text).unwrap();
    let out = e.dir.path().join("out.uap");
    ultar_pkg::pack_and_sign(&manifest, &src, &out, key).unwrap();
    out
}

fn open(e: &Env, uap: &Path, limits: StreamLimits) -> Result<ultar_pkg::StreamedPackage, String> {
    let (system, store) = (e.dir.path().join("system"), e.dir.path().join("store"));
    open_stream(uap, &[&system, &store], limits).map(|(index, package)| {
        assert_eq!(index, 1, "the store key signed it");
        package
    })
}

fn dest(e: &Env) -> PathBuf {
    let dest = e.dir.path().join("dest");
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir(&dest).unwrap();
    dest
}

#[test]
fn a_package_of_many_pieces_is_verified_and_unpacked_from_the_file() {
    let e = env();
    let uap = build(&e, &e.private_key);
    let mut package = open(&e, &uap, SMALL).unwrap();
    assert!(package.payload_len() > 290_000, "payload spans many pieces");
    let whole = ultar_pkg::open_signed(&uap, &e.dir.path().join("store")).unwrap();
    assert_eq!(package.manifest, whole.manifest);
    assert_eq!(package.payload_len(), whole.payload.len() as u64);
    let dest = dest(&e);
    package.unpack_payload(&dest, PayloadLimits::APP).unwrap();
    assert_eq!(
        std::fs::read(dest.join("bin/engine")).unwrap(),
        noise(200_000, 7)
    );
    assert_eq!(
        std::fs::read(dest.join("data.bin")).unwrap(),
        noise(100_000, 9)
    );
    // the unpack limits hold for a streamed payload as well
    let tight = PayloadLimits {
        max_bytes: 250_000,
        max_entries: 16,
    };
    let mut package = open(&e, &uap, SMALL).unwrap();
    assert_eq!(
        package.unpack_payload(&self::dest(&e), tight),
        Err(PayloadError::TooLarge)
    );
}

#[test]
fn a_changed_cut_or_foreign_package_is_refused_before_anything_is_unpacked() {
    let e = env();
    let good = std::fs::read(build(&e, &e.private_key)).unwrap();
    let uap = e.dir.path().join("bad.uap");
    // one byte of the payload changed
    let mut flipped = good.clone();
    flipped[good.len() / 2] ^= 1;
    std::fs::write(&uap, &flipped).unwrap();
    assert!(open(&e, &uap, SMALL).is_err());
    // cut in the payload, and cut right before the signature
    for keep in [good.len() / 2, good.len() - 2048] {
        std::fs::write(&uap, &good[..keep]).unwrap();
        assert!(open(&e, &uap, SMALL).is_err(), "cut at {keep}");
    }
    // signed by a key the device does not trust
    let foreign = build(&e, &ultar_pkg::keygen().0);
    assert!(open(&e, &foreign, SMALL).is_err());
    // larger than allowed: refused by its size alone
    let limits = StreamLimits {
        max_package: good.len() as u64 - 1,
        ..SMALL
    };
    std::fs::write(&uap, &good).unwrap();
    assert!(open(&e, &uap, limits).is_err());
    assert!(open(&e, &uap, SMALL).is_ok(), "the untouched bytes pass");
}

#[test]
fn a_member_twice_is_refused() {
    let e = env();
    let good = std::fs::read(build(&e, &e.private_key)).unwrap();
    // the archive's end (two empty blocks) replaced by a second, other manifest
    let mut tb = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(4);
    h.set_mode(0o644);
    tb.append_data(&mut h, ultar_pkg::M_MANIFEST, &b"id=1"[..])
        .unwrap();
    let extra = tb.into_inner().unwrap();
    let end = good.len() - good.iter().rev().take_while(|b| **b == 0).count();
    let mut twice = good[..end.next_multiple_of(512)].to_vec();
    twice.extend_from_slice(&extra);
    let uap = e.dir.path().join("twice.uap");
    std::fs::write(&uap, &twice).unwrap();
    assert!(open(&e, &uap, SMALL)
        .unwrap_err()
        .contains("pkg.stream.member_twice"));
}

#[test]
fn a_file_changed_after_the_check_is_not_what_gets_unpacked() {
    let e = env();
    let uap = build(&e, &e.private_key);
    let mut package = open(&e, &uap, SMALL).unwrap();
    // the signature was verified; now the payload changes in place (same open file)
    let mut bytes = std::fs::read(&uap).unwrap();
    let at = bytes.len() - 4096;
    bytes[at] ^= 1;
    let mut file = std::fs::OpenOptions::new().write(true).open(&uap).unwrap();
    std::io::Write::write_all(&mut file, &bytes).unwrap();
    assert!(package
        .unpack_payload(&dest(&e), PayloadLimits::APP)
        .is_err());
}

#[test]
fn both_passes_tell_how_far_they_got_and_the_payload_names_its_unpacked_size() {
    let e = env();
    let uap = build(&e, &e.private_key);
    let (system, store) = (e.dir.path().join("system"), e.dir.path().join("store"));
    let mut hashed = Vec::new();
    let (_, mut package) =
        ultar_pkg::open_stream_watched(&uap, &[&system, &store], SMALL, &mut |done, of| {
            hashed.push((done, of))
        })
        .unwrap();
    let len = package.payload_len();
    assert!(hashed.len() > 100, "one report per piece");
    assert!(hashed.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(hashed.last(), Some(&(len, len)));
    // the archive inside: both files and their headers, never less than the files
    let hint = package.unpacked_hint().unwrap();
    assert!((300_000..400_000).contains(&hint), "{hint}");
    let mut read = Vec::new();
    package
        .unpack_payload_watched(&dest(&e), PayloadLimits::APP, &mut |done, of| {
            read.push((done, of))
        })
        .unwrap();
    assert!(read.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(read.last(), Some(&(len, len)));
}

/// A memory file system of 64 KiB at `at`; `false` where this process may not mount.
fn tiny_disk(at: &Path) -> bool {
    std::fs::create_dir_all(at).unwrap();
    std::process::Command::new("mount")
        .args(["-t", "tmpfs", "-o", "size=64k", "tmpfs"])
        .arg(at)
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn a_full_disk_is_its_own_answer() {
    let e = env();
    let uap = build(&e, &e.private_key);
    let disk = e.dir.path().join("disk");
    if !tiny_disk(&disk) {
        eprintln!("skipped: mounting needs root");
        return;
    }
    let mut package = open(&e, &uap, SMALL).unwrap();
    let result = package.unpack_payload(&disk, PayloadLimits::APP);
    let _ = std::process::Command::new("umount").arg(&disk).status();
    assert_eq!(result, Err(PayloadError::NoSpace));
}
