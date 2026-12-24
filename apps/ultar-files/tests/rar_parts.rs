//! Multi-part RAR archives through `ultar-unrar`: a set named `name.part1.rar` … or the old
//! way (`name.rar`, `name.r00` …) unpacks whole from any part into one folder named after the
//! set, can be looked into, and a part that is a link to elsewhere makes Files hand over no
//! folder at all (the set then reads as damaged, nothing is written outside).
mod common;

use common::*;
use std::path::PathBuf;
use ultar_files::fs::archive::extract_with;
use ultar_files::fs::archive_more::list;
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};
use ultar_files::fs::{rar, AreaId};

/// A file that does not pack small, so the set has several parts.
fn noise(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// A RAR 5 set of 64 KiB parts (the `rars` writer, Apache-2.0).
fn parts(data: &[u8]) -> Vec<Vec<u8>> {
    parts_of(data, 64 * 1024)
}

fn parts_of(data: &[u8], size: u64) -> Vec<Vec<u8>> {
    let mut b = rars::Builder::new(rars::version::ArchiveVersion::Rar50)
        .store(true)
        .volume_size(Some(size));
    b.add_bytes(b"big.bin".to_vec(), data.to_vec(), None, None)
        .unwrap();
    b.add_bytes(b"small.txt".to_vec(), b"hello".to_vec(), None, None)
        .unwrap();
    b.build_volumes(None).unwrap()
}

fn unpack(root: &Root, name: &str) -> Report {
    rar::use_program(PathBuf::from(env!("CARGO_BIN_EXE_ultar-unrar")));
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    extract_with(&mut job, &fs, &loc(AreaId::Documents, &[name]), None)
}

#[test]
fn a_set_of_parts_unpacks_whole_from_any_part() {
    let data = noise(200 * 1024);
    let set = parts(&data);
    assert!(set.len() >= 3, "{} parts", set.len());
    for chosen in [1, 2] {
        let root = Root::new();
        for (i, part) in set.iter().enumerate() {
            root.write(&format!("documents/Film.part{}.rar", i + 1), part);
        }
        let report = unpack(&root, &format!("Film.part{chosen}.rar"));
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        // one folder named after the set
        assert_eq!(
            std::fs::read(root.path("documents/Film/big.bin")).unwrap(),
            data
        );
        assert_eq!(
            std::fs::read(root.path("documents/Film/small.txt")).unwrap(),
            b"hello"
        );
    }
}

/// The small set of the run on the Ultar kernel (`tools/kern-test/apps-funktion.py`, step "rar"):
/// checked in, and made anew into `ULTAR_RAR_OUT`.
#[test]
fn the_set_of_the_kernel_run_is_whole() {
    let data = noise(20 * 1024);
    if let Ok(dir) = std::env::var("ULTAR_RAR_OUT") {
        for (i, part) in parts_of(&data, 8 * 1024).iter().enumerate() {
            let name = format!("satz.part{}.rar", i + 1);
            std::fs::write(std::path::Path::new(&dir).join(name), part).unwrap();
        }
    }
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rar");
    let root = Root::new();
    for i in 1..=3 {
        let name = format!("satz.part{i}.rar");
        let part = std::fs::read(folder.join(&name)).unwrap();
        root.write(&format!("documents/{name}"), &part);
    }
    let report = unpack(&root, "satz.part1.rar");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(std::fs::read(root.path("documents/satz/big.bin")).unwrap(), data);
}

#[test]
fn an_old_style_set_unpacks_and_is_listed() {
    let data = noise(150 * 1024);
    let set = parts(&data);
    let root = Root::new();
    root.write("documents/alt.rar", &set[0]);
    for (i, part) in set.iter().enumerate().skip(1) {
        root.write(&format!("documents/alt.r{:02}", i - 1), part);
    }
    rar::use_program(PathBuf::from(env!("CARGO_BIN_EXE_ultar-unrar")));
    let listing = list(&root.fs(), &loc(AreaId::Documents, &["alt.rar"])).unwrap();
    let names: Vec<&str> = listing.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, ["big.bin", "small.txt"]);
    let report = unpack(&root, "alt.rar");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(
        std::fs::read(root.path("documents/alt/big.bin")).unwrap(),
        data
    );
}

#[test]
fn a_part_that_is_a_link_is_not_followed() {
    let data = noise(200 * 1024);
    let set = parts(&data);
    let root = Root::new();
    root.write("documents/Film.part1.rar", &set[0]);
    // the second part lies outside the person's folders and is reached by a link
    root.write("home/elsewhere.rar", &set[1]);
    std::os::unix::fs::symlink(
        root.path("home/elsewhere.rar"),
        root.path("documents/Film.part2.rar"),
    )
    .unwrap();
    for (i, part) in set.iter().enumerate().skip(2) {
        root.write(&format!("documents/Film.part{}.rar", i + 1), part);
    }
    let report = unpack(&root, "Film.part1.rar");
    // without the folder the program sees one part: the big file cannot be whole
    assert!(!report.failed.is_empty());
    let big = root.path("documents/Film/big.bin");
    assert!(!exists(&big) || std::fs::read(&big).unwrap() != data);
}
