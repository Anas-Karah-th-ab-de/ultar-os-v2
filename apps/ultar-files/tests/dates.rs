//! The date of a file goes with it (`fs/dates.rs`): out of every kind of archive that Files packs or
//! unpacks, into a copy, to another drive – and with it the dates of the folders.
mod common;

use common::packing::{packed, run};
use common::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use ultar_files::fs::archive::{extract, How, PackFormat};
use ultar_files::fs::copy::Policy;
use ultar_files::fs::{rar, AreaId};

/// 2011-03-04 05:06:08 and 2024-07-01 10:20:30 (UTC).
const WINTER: u64 = 1_299_215_168;
const SUMMER: u64 = 1_719_829_230;

/// The clock here is three hours ahead (every test of this file: it is asked in the environment).
fn zone() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::env::set_var(ultar_i18n::tz::SESSION_ZONE, "Asia/Riyadh"));
}

fn give(path: &Path, date: u64) {
    let open = std::fs::File::open(path).unwrap();
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(date);
    open.set_modified(at).unwrap();
}

fn date(path: PathBuf) -> u64 {
    let at = std::fs::metadata(&path).and_then(|m| m.modified());
    let at = at.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

/// `documents/Reise` with a file of the winter, a folder and an empty one of the summer, and `c.txt`.
fn dated() -> Root {
    zone();
    let root = Root::new();
    root.write("documents/Reise/عقود/a.txt", b"alpha");
    root.write("documents/c.txt", &b"gamma\n".repeat(40_000));
    std::fs::create_dir_all(root.path("documents/Reise/empty")).unwrap();
    let old = |rel: &str, date| give(&root.path(&format!("documents/{rel}")), date);
    old("Reise/عقود/a.txt", WINTER);
    old("c.txt", SUMMER);
    old("Reise/عقود", WINTER + 60);
    old("Reise/empty", SUMMER);
    old("Reise", SUMMER + 60);
    root
}

/// What [`dated`] made has its dates below `documents/<below>`.
fn kept(root: &Root, below: &str, what: &str) {
    for (rel, was) in [
        ("Reise/عقود/a.txt", WINTER),
        ("c.txt", SUMMER),
        ("Reise/عقود", WINTER + 60),
        ("Reise/empty", SUMMER),
        ("Reise", SUMMER + 60),
    ] {
        let is = date(root.path(&format!("documents/{below}/{rel}")));
        assert_eq!(is, was, "{what}: {rel}");
    }
}

#[test]
fn what_is_unpacked_has_the_dates_of_the_archive() {
    for format in PackFormat::ALL {
        let root = dated();
        let how = How {
            format,
            password: None,
            part: None,
        };
        let name = format!("Alles{}", format.ending());
        assert!(packed(&root, &name, &how).failed.is_empty(), "{name}");
        let archive = loc(AreaId::Documents, &[&name]);
        let report = run(&root, |job, fs| extract(job, fs, &archive));
        assert!(report.failed.is_empty(), "{name}: {report:?}");
        kept(&root, "Alles", &name);
        // the folder it was unpacked into is new
        assert!(date(root.path("documents/Alles")) > SUMMER + 60, "{name}");
    }
}

#[test]
fn a_zip_that_names_the_moment_counts_before_its_clock() {
    zone();
    let root = Root::new();
    // (a clock of 1996, and the moment in UTC beside it, as Info-ZIP writes it)
    let clock = zip::DateTime::from_date_and_time(1996, 2, 3, 4, 5, 6).unwrap();
    let mut options = zip::write::FileOptions::default().last_modified_time(clock);
    let mut named = vec![1u8];
    named.extend((WINTER as u32).to_le_bytes());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("uhr", options.clone()).unwrap();
    options.add_extra_field(0x5455, named, false).unwrap();
    zip.start_file("weltzeit", options).unwrap();
    root.write("documents/z.zip", &zip.finish().unwrap().into_inner());
    let archive = loc(AreaId::Documents, &["z.zip"]);
    run(&root, |job, fs| extract(job, fs, &archive));
    assert_eq!(date(root.path("documents/z/weltzeit")), WINTER);
    // 1996-02-03 04:05:06, three hours ahead of UTC
    assert_eq!(date(root.path("documents/z/uhr")), 823_309_506);
}

#[test]
fn a_rar_brings_its_dates_too() {
    use rars::version::ArchiveVersion as Version;
    zone();
    rar::use_program(PathBuf::from(env!("CARGO_BIN_EXE_ultar-unrar")));
    let root = Root::new();
    // RAR 5 names the moment, RAR 4 the clock (2011-03-04 05:06:08, as DOS writes it)
    let clock = (31 << 9 | 3 << 5 | 4) << 16 | (5 << 11 | 6 << 5 | 4);
    for (version, date_in, date_out) in [
        (Version::Rar50, WINTER as u32, WINTER),
        (Version::Rar29, clock, WINTER - 3 * 3600),
    ] {
        let mut b = rars::Builder::new(version).store(true);
        b.add_directory(b"o".to_vec(), Some(date_in), None).unwrap();
        let name = b"o/a.txt".to_vec();
        b.add_bytes(name, b"alpha".to_vec(), Some(date_in), None).unwrap();
        root.write("documents/r.rar", &b.to_bytes().unwrap());
        let archive = loc(AreaId::Documents, &["r.rar"]);
        let report = run(&root, |job, fs| extract(job, fs, &archive));
        let made = report.done[0].1.name().unwrap().to_owned();
        for rel in ["o/a.txt", "o"] {
            let is = date(root.path(&format!("documents/{made}/{rel}")));
            assert_eq!(is, date_out, "{version:?} {rel}: {report:?}");
        }
    }
}

#[test]
fn a_copy_and_what_goes_to_another_drive_keep_their_dates() {
    let root = dated();
    let sources = ["Reise", "c.txt"].map(|n| loc(AreaId::Documents, &[n]));
    std::fs::create_dir(root.path("documents/Kopie")).unwrap();
    let to = loc(AreaId::Documents, &["Kopie"]);
    let report = run(&root, |job, _| job.copy(&sources, &to, Policy::Ask));
    assert!(report.failed.is_empty(), "{report:?}");
    kept(&root, "Kopie", "copied");
    // into a folder that is there: that one is of today
    let old = root.path("documents/Kopie/Reise/عقود/a.txt");
    std::fs::remove_file(&old).unwrap();
    give(&root.path("documents/Kopie/Reise/عقود"), WINTER);
    run(&root, |job, _| job.copy(&sources, &to, Policy::Replace));
    assert_eq!(date(old), WINTER);
    assert!(date(root.path("documents/Kopie/Reise/عقود")) > SUMMER + 60);
}
