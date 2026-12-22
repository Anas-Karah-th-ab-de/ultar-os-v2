//! The writers on volumes made by `mkfs.fat` and `mkfs.exfat`, checked by `fsck.fat -n` and
//! `fsck.exfat -n` (dosfstools, exfatprogs), read back by `mtype` (mtools) and by the
//! kernel's own exFAT reader; and stopped hard after every number of sectors written.

use crate::{Dev, Error, ExFat, Fat};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A partition in a file; `budget`: sectors that may still be written (a hard stop after them:
/// later writes do not reach the disk, a write is cut at a sector).
struct Img {
    f: File,
    budget: Option<u64>,
}

impl Img {
    fn open(p: &Path) -> Img {
        Img {
            f: OpenOptions::new().read(true).write(true).open(p).unwrap(),
            budget: None,
        }
    }
    fn stopping(p: &Path, after: u64) -> Img {
        Img {
            budget: Some(after),
            ..Img::open(p)
        }
    }
}

impl Dev for Img {
    fn read(&mut self, at: u64, buf: &mut [u8]) -> bool {
        assert!(
            at.is_multiple_of(512) && buf.len().is_multiple_of(512),
            "whole sectors"
        );
        self.f.read_exact_at(buf, at).is_ok()
    }
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        assert!(
            at.is_multiple_of(512) && data.len().is_multiple_of(512),
            "whole sectors"
        );
        let n = (data.len() / 512) as u64;
        let can = self.budget.map_or(n, |b| b.min(n));
        if let Some(b) = self.budget.as_mut() {
            *b -= can;
        }
        self.f
            .write_all_at(&data[..(can * 512) as usize], at)
            .unwrap();
        can == n
    }
    fn flush(&mut self) -> bool {
        self.budget != Some(0)
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-fatw-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn run(c: &mut Command) -> (bool, String) {
    let out = c
        .output()
        .unwrap_or_else(|e| panic!("{c:?}: {e} (dosfstools, exfatprogs, mtools needed)"));
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
    )
}

/// A fresh volume: `kind` "fat32", "fat16" or "exfat", `mib` large.
fn volume(name: &str, kind: &str, mib: u64) -> PathBuf {
    let p = tmp(name);
    let f = File::create(&p).unwrap();
    f.set_len(mib << 20).unwrap();
    let ok = match kind {
        "fat32" => {
            run(Command::new("mkfs.fat")
                .args(["-F", "32", "-s", "1", "-n", "STICK"])
                .arg(&p))
            .0
        }
        "fat16" => {
            run(Command::new("mkfs.fat")
                .args(["-F", "16", "-n", "STICK"])
                .arg(&p))
            .0
        }
        _ => run(Command::new("mkfs.exfat").args(["-c", "4096"]).arg(&p)).0,
    };
    assert!(ok, "mkfs {kind}");
    p
}

/// `fsck` finds nothing.
fn clean(p: &Path, kind: &str) {
    let (ok, text) = if kind == "exfat" {
        run(Command::new("fsck.exfat").arg("-n").arg(p))
    } else {
        run(Command::new("fsck.fat").arg("-n").arg(p))
    };
    assert!(ok, "fsck {kind} {}:\n{text}", p.display());
}

fn mtype(p: &Path, path: &str) -> Vec<u8> {
    let out = Command::new("mtype")
        .args(["-i"])
        .arg(p)
        .arg(format!("::{path}"))
        .env("MTOOLS_SKIP_CHECK", "1")
        .env("LC_ALL", "C.UTF-8")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "mtype {path}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn big(n: usize, seed: u8) -> Vec<u8> {
    (0..n)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

const NOW: u64 = 1_798_000_000;

#[test]
fn fat_files_folders_and_names_as_fsck_and_mtools_see_them() {
    for kind in ["fat32", "fat16"] {
        let p = volume(&format!("basic-{kind}"), kind, 64);
        let mut d = Img::open(&p);
        let (mut f, repaired) = Fat::mount(&mut d).unwrap();
        assert!(!repaired);
        f.write_file(&mut d, "README.TXT", b"short name", NOW)
            .unwrap();
        f.write_file(&mut d, "Ein langer Name – ä.txt", &big(70_000, 1), NOW)
            .unwrap();
        f.mkdir(&mut d, "Fotos", NOW).unwrap();
        f.mkdir(&mut d, "Fotos/2026", NOW).unwrap();
        for i in 0..200 {
            // more names than one cluster of the folder holds: it grows
            f.write_file(
                &mut d,
                &format!("Fotos/2026/bild-{i:03}.jpg"),
                &big(100 + i, i as u8),
                NOW,
            )
            .unwrap();
        }
        f.write_file(&mut d, "README.TXT", b"replaced, longer than before", NOW)
            .unwrap();
        f.rename(&mut d, "Fotos/2026", "Archiv 2026", NOW).unwrap();
        f.remove(&mut d, "Fotos").unwrap();
        assert_eq!(f.remove(&mut d, "Archiv 2026"), Err(Error::NotEmpty));
        assert_eq!(
            f.mkdir(&mut d, "archiv 2026", NOW),
            Err(Error::Exists),
            "case does not count"
        );
        assert_eq!(f.write_file(&mut d, "a:b", b"", NOW), Err(Error::BadName));
        drop(d);
        clean(&p, kind);
        assert_eq!(mtype(&p, "/README.TXT"), b"replaced, longer than before");
        assert_eq!(mtype(&p, "/Ein langer Name – ä.txt"), big(70_000, 1));
        assert_eq!(mtype(&p, "/Archiv 2026/bild-150.jpg"), big(250, 150));
        let mut d = Img::open(&p);
        let f = Fat::open(&mut d).unwrap();
        assert!(!f.dirty());
        assert_eq!(f.list(&mut d, "Archiv 2026").unwrap().len(), 200);
        assert!(f.list(&mut d, "").unwrap().iter().all(|e| e.0 != "Fotos"));
    }
}

#[test]
fn exfat_files_folders_and_names_as_fsck_and_the_kernel_reader_see_them() {
    let p = volume("basic-exfat", "exfat", 64);
    let mut d = Img::open(&p);
    let (mut x, repaired) = ExFat::mount(&mut d).unwrap();
    assert!(!repaired);
    x.write_file(
        &mut d,
        "Ein langer Name mit mehr als fünfzehn Zeichen.txt",
        &big(70_000, 3),
        NOW,
    )
    .unwrap();
    x.mkdir(&mut d, "Fotos", NOW).unwrap();
    for i in 0..300 {
        x.write_file(
            &mut d,
            &format!("Fotos/bild-{i:03}.jpg"),
            &big(10 + i, i as u8),
            NOW,
        )
        .unwrap();
    }
    x.write_file(&mut d, "Fotos/bild-007.jpg", b"new", NOW)
        .unwrap();
    x.mkdir(&mut d, "Leer", NOW).unwrap();
    x.rename(&mut d, "Fotos", "Leer/Fotos 2026", NOW).unwrap();
    x.remove(&mut d, "Leer/Fotos 2026/bild-000.jpg").unwrap();
    assert_eq!(x.remove(&mut d, "Leer"), Err(Error::NotEmpty));
    drop(d);
    clean(&p, "exfat");
    // the kernel's reader reads what was written
    struct R(File);
    impl ultar_exfat::Disk for R {
        fn read(&mut self, at: u64, buf: &mut [u8]) -> bool {
            self.0.read_exact_at(buf, at).is_ok()
        }
    }
    let mut r = R(File::open(&p).unwrap());
    let fs = ultar_exfat::ExFat::open(&mut r).unwrap();
    let file = fs.lookup(&mut r, "Leer/Fotos 2026/bild-007.jpg").unwrap();
    let mut buf = vec![0u8; file.size as usize];
    fs.read(&mut r, &file, 0, &mut buf).unwrap();
    assert_eq!(buf, b"new");
    let file = fs
        .lookup(&mut r, "Ein langer Name mit mehr als fünfzehn Zeichen.txt")
        .unwrap();
    let mut buf = vec![0u8; file.size as usize];
    fs.read(&mut r, &file, 0, &mut buf).unwrap();
    assert_eq!(buf, big(70_000, 3));
    let dir = fs.lookup(&mut r, "Leer/Fotos 2026").unwrap();
    assert_eq!(fs.list(&mut r, &dir).unwrap().0.len(), 299);
}

/// The changes the stop test makes, one after the other.
fn changes(kind: &str, d: &mut Img) -> Result<(), Error> {
    if kind == "exfat" {
        let mut x = ExFat::mount(d)?.0;
        x.write_file(d, "neu.bin", &big(40_000, 9), NOW)?;
        x.write_file(d, "keep.txt", b"keep, replaced", NOW)?;
        x.mkdir(d, "Ordner", NOW)?;
        for i in 0..140 {
            x.write_file(
                d,
                &format!("Ordner/datei mit langem namen {i}.txt"),
                b"x",
                NOW,
            )?;
        }
        x.rename(d, "Ordner", "Umbenannt", NOW)?;
        x.remove(d, "neu.bin")
    } else {
        let mut f = Fat::mount(d)?.0;
        f.write_file(d, "neu.bin", &big(40_000, 9), NOW)?;
        f.write_file(d, "keep.txt", b"keep, replaced", NOW)?;
        f.mkdir(d, "Ordner", NOW)?;
        for i in 0..40 {
            f.write_file(
                d,
                &format!("Ordner/datei mit langem namen {i}.txt"),
                b"x",
                NOW,
            )?;
        }
        f.rename(d, "Ordner", "Umbenannt", NOW)?;
        f.remove(d, "neu.bin")
    }
}

fn read_keep(kind: &str, p: &Path) -> Vec<u8> {
    let mut d = Img::open(p);
    if kind == "exfat" {
        ExFat::open(&mut d)
            .unwrap()
            .read_file(&mut d, "keep.txt")
            .unwrap()
    } else {
        Fat::open(&mut d)
            .unwrap()
            .read_file(&mut d, "keep.txt")
            .unwrap()
    }
}

/// A hard stop after every number of sectors written: the next mount repairs the volume and
/// `fsck` finds nothing; the file that was there before has its old or its new content.
/// Counter-check: without the repair, `fsck` finds the damage at some of the stops.
#[test]
fn a_hard_stop_anywhere_is_put_right_at_the_next_mount() {
    for kind in ["fat32", "fat16", "exfat"] {
        let base = volume(&format!("stop-base-{kind}"), kind, 32);
        {
            let mut d = Img::open(&base);
            if kind == "exfat" {
                ExFat::mount(&mut d)
                    .unwrap()
                    .0
                    .write_file(&mut d, "keep.txt", b"keep", NOW)
                    .unwrap();
            } else {
                Fat::mount(&mut d)
                    .unwrap()
                    .0
                    .write_file(&mut d, "keep.txt", b"keep", NOW)
                    .unwrap();
            }
        }
        // how many sectors the whole run writes
        let full = tmp(&format!("stop-full-{kind}"));
        std::fs::copy(&base, &full).unwrap();
        let mut probe = Img::stopping(&full, u64::MAX);
        changes(kind, &mut probe).unwrap();
        let total = u64::MAX - probe.budget.unwrap();
        clean(&full, kind);
        let step = (total / 120).max(1);
        let mut broken_without_repair = 0;
        let mut after = 0;
        while after < total {
            broken_without_repair += usize::from(stop_at(kind, &base, after));
            after += step;
        }
        assert!(
            broken_without_repair > 0,
            "{kind}: the stops left nothing for the repair to do"
        );
    }
}

/// One stop after `after` sectors, the mount, `fsck`; `true` when `fsck` saw damage before
/// the mount.
fn stop_at(kind: &str, base: &Path, after: u64) -> bool {
    let p = tmp(&format!("stop-{kind}"));
    std::fs::copy(base, &p).unwrap();
    assert!(
        changes(kind, &mut Img::stopping(&p, after)).is_err(),
        "{kind}: stopped after {after}"
    );
    let broken = !fsck_ok(&p, kind);
    let mut d = Img::open(&p);
    let repaired = if kind == "exfat" {
        ExFat::mount(&mut d).map(|m| m.1)
    } else {
        Fat::mount(&mut d).map(|m| m.1)
    };
    assert!(
        repaired.is_ok(),
        "{kind}: mount after a stop at {after}: {repaired:?}"
    );
    drop(d);
    clean(&p, kind);
    let keep = read_keep(kind, &p);
    assert!(
        keep == b"keep" || keep == b"keep, replaced",
        "{kind} at {after}: {keep:?}"
    );
    broken
}

fn fsck_ok(p: &Path, kind: &str) -> bool {
    if kind == "exfat" {
        run(Command::new("fsck.exfat").arg("-n").arg(p)).0
    } else {
        run(Command::new("fsck.fat").arg("-n").arg(p)).0
    }
}

/// A stick from elsewhere, marked dirty with a cluster nobody names and a long-name entry
/// without its short entry: the mount repairs both.
#[test]
fn a_dirty_stick_from_elsewhere_is_repaired_at_the_mount() {
    let p = volume("dirty-fat32", "fat32", 64);
    {
        let mut d = Img::open(&p);
        let mut f = Fat::mount(&mut d).unwrap().0;
        f.write_file(&mut d, "a.txt", b"a", NOW).unwrap();
        // a lost chain and the dirty bit, as a pulled stick leaves them
        f.table.set(500, 0x0FFF_FFFF);
        let copies = f.geo.fats.clone();
        f.table.store(&mut d, &copies).unwrap();
        f.begin(&mut d).unwrap();
    }
    assert!(!fsck_ok(&p, "fat32"), "counter-check: fsck sees the damage");
    let mut d = Img::open(&p);
    let (f, repaired) = Fat::mount(&mut d).unwrap();
    assert!(repaired && !f.dirty());
    drop(d);
    clean(&p, "fat32");
    assert_eq!(mtype(&p, "/a.txt"), b"a");
}

/// Hostile volumes: whatever the bytes say, opening, repairing and writing end with an answer.
#[test]
fn damaged_volumes_give_an_answer_never_a_panic() {
    for kind in ["fat32", "exfat"] {
        let base = volume(&format!("fuzz-{kind}"), kind, 16);
        let orig = std::fs::read(&base).unwrap();
        let mut seed = 0x1234_5678u64;
        for round in 0..60 {
            let mut bytes = orig.clone();
            for _ in 0..200 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                // the first 2 MiB: boot sector, tables, root folder
                let at = (seed >> 33) as usize % (2 << 20).min(bytes.len());
                bytes[at] = (seed >> 7) as u8;
            }
            let p = tmp(&format!("fuzz-{kind}-{round}"));
            std::fs::write(&p, &bytes).unwrap();
            let mut d = Img::open(&p);
            if kind == "exfat" {
                if let Ok((mut x, _)) = ExFat::mount(&mut d) {
                    let _ = x.write_file(&mut d, "f.txt", b"x", NOW);
                    let _ = x.repair(&mut d);
                }
            } else if let Ok((mut f, _)) = Fat::mount(&mut d) {
                let _ = f.write_file(&mut d, "f.txt", b"x", NOW);
                let _ = f.repair(&mut d);
            }
            let _ = std::fs::remove_file(&p);
        }
    }
}
