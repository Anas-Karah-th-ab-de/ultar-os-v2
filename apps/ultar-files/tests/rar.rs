//! RAR archives through the unpacker process (`ultar-unrar`) on a real temporary file system:
//! real WinRAR and RAR 4 archives unpack to the right bytes, locked ones open only with the right
//! password, and hostile ones (a name that points outside, a Windows `..\`, a link, a damaged
//! or a false archive) write nothing outside the new folder and leave nothing half-made.
mod common;

use common::*;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use ultar_files::fs::archive::{extract_with, format_of, Format};
use ultar_files::fs::archive_more::{list, locked};
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};
use ultar_files::fs::{rar, AreaId, FsError};

fn setup() {
    rar::use_program(PathBuf::from(env!("CARGO_BIN_EXE_ultar-unrar")));
}

fn unpack(root: &Root, name: &str, password: Option<&str>) -> Report {
    setup();
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    extract_with(&mut job, &fs, &loc(AreaId::Documents, &[name]), password)
}

fn sha(path: PathBuf) -> String {
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/rar")
        .join(name);
    std::fs::read(p).unwrap()
}

/// A RAR 5 archive made here (the `rars` writer, Apache-2.0).
fn rar5(store: bool, password: Option<&str>, add: impl FnOnce(&mut rars::Builder)) -> Vec<u8> {
    let mut b = rars::Builder::new(rars::version::ArchiveVersion::Rar50)
        .store(store)
        .password(password.map(|p| p.as_bytes().to_vec()));
    add(&mut b);
    b.to_bytes().unwrap()
}

/// Puts `to` in place of the entry name `from` (same length) and mends the header checksum: the
/// writer refuses hostile names, a real attacker does not.
fn rename(mut archive: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at = archive
        .windows(from.len())
        .position(|w| w == from)
        .expect("name in the archive");
    // the block around it: CRC32, then the header size as a variable-length number
    let start = (at.saturating_sub(64)..at)
        .find(|&p| {
            let (mut size, mut shift, mut q) = (0usize, 0, p + 4);
            while q < archive.len() && shift < 28 {
                size |= usize::from(archive[q] & 0x7f) << shift;
                shift += 7;
                q += 1;
                if archive[q - 1] & 0x80 == 0 {
                    break;
                }
            }
            let end = q + size;
            end > at
                && end <= archive.len()
                && crc32fast::hash(&archive[p + 4..end]).to_le_bytes() == archive[p..p + 4]
        })
        .expect("header of the name");
    archive[at..at + to.len()].copy_from_slice(to);
    let (mut size, mut shift, mut q) = (0usize, 0, start + 4);
    loop {
        size |= usize::from(archive[q] & 0x7f) << shift;
        shift += 7;
        q += 1;
        if archive[q - 1] & 0x80 == 0 {
            break;
        }
    }
    let crc = crc32fast::hash(&archive[start + 4..q + size]);
    archive[start..start + 4].copy_from_slice(&crc.to_le_bytes());
    archive
}

#[test]
fn rar_is_known_by_its_ending() {
    assert_eq!(format_of("Fotos.RAR"), Some((Format::Rar, "Fotos")));
    assert_eq!(format_of("x.part1.rar"), Some((Format::Rar, "x.part1")));
    assert_eq!(format_of(".rar"), None);
}

#[test]
fn a_winrar_archive_unpacks_to_the_right_bytes() {
    // WinRAR 7.12, solid, one file in 245 blocks (from rarchive's tests, MIT)
    let root = Root::new();
    root.write("documents/blocks.rar", &fixture("many-blocks.rar"));
    let report = unpack(&root, "blocks.rar", None);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.done.len(), 1);
    assert_eq!(
        sha(root.path("documents/blocks/a.txt")),
        "3782fc0ed1c9f910a76a3ced7a6838924c687459246bbb63ebaa95c38a43f861"
    );
    assert_eq!(
        sha(root.path("documents/blocks/e.bin")),
        "6ff9c15cbf562d92bb2d3d5d8c2f3da2115f379b521dddf5c7456aa7051c67eb"
    );
}

#[test]
fn a_rar4_ppmd_archive_unpacks_with_its_folder() {
    let root = Root::new();
    root.write("documents/alt.rar", &fixture("ppmd.rar"));
    let report = unpack(&root, "alt.rar", None);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(root.path("documents/alt/klasör").is_dir());
    assert_eq!(
        sha(root.path("documents/alt/metin.txt")),
        "b14594733702bf311a0315d07ad6ecac1a09c7e2d970675caf2651723bf0898e"
    );
    assert_eq!(
        sha(root.path("documents/alt/metin2.txt")),
        "3f06f5f38653d44e00f7ff828f34ccc9959abbf1f87e3e0942f68e09323a82c9"
    );
}

#[test]
fn a_look_into_a_rar_lists_it_without_writing() {
    setup();
    let root = Root::new();
    root.write("documents/alt.rar", &fixture("ppmd.rar"));
    let listing = list(&root.fs(), &loc(AreaId::Documents, &["alt.rar"])).unwrap();
    let names: Vec<_> = listing
        .entries
        .iter()
        .map(|e| (e.path.as_str(), e.size, e.folder))
        .collect();
    assert_eq!(
        names,
        [
            ("klasör", 0, true),
            ("metin.txt", 90000, false),
            ("metin2.txt", 70000, false)
        ]
    );
    assert!(!listing.more);
    assert!(!root.path("documents/alt").exists());
}

#[test]
fn names_that_point_outside_are_refused_and_the_rest_unpacks() {
    let data = rar5(false, None, |b| {
        b.add_directory(b"top".to_vec(), None, None).unwrap();
        b.add_bytes(
            "top/ملف.txt".as_bytes().to_vec(),
            b"alpha".to_vec(),
            None,
            None,
        )
        .unwrap();
        b.add_bytes(b"XX/evil.txt".to_vec(), b"outside".to_vec(), None, None)
            .unwrap();
        b.add_bytes(b"YY\\win.txt".to_vec(), b"outside".to_vec(), None, None)
            .unwrap();
    });
    let data = rename(data, b"XX/evil.txt", b"../evil.txt");
    let data = rename(data, b"YY\\win.txt", b"..\\win.txt");
    let root = Root::new();
    root.write("documents/h.rar", &data);
    let report = unpack(&root, "h.rar", None);
    assert_eq!(
        std::fs::read(root.path("documents/h/top/ملف.txt")).unwrap(),
        b"alpha"
    );
    for outside in [
        "evil.txt",
        "win.txt",
        "documents/evil.txt",
        "documents/win.txt",
    ] {
        assert!(!exists(&root.path(outside)), "{outside}");
    }
    assert_eq!(
        report
            .failed
            .iter()
            .filter(|(_, e)| *e == FsError::BadName)
            .count(),
        2,
        "{:?}",
        report.failed
    );
    assert_eq!(report.done.len(), 1);
}

#[test]
fn a_link_in_the_archive_is_never_made() {
    let data = rar5(true, None, |b| {
        b.add_bytes(b"a.txt".to_vec(), b"alpha".to_vec(), None, None)
            .unwrap();
        b.add_unix_symlink(
            b"passwd".to_vec(),
            b"/etc/passwd".to_vec(),
            false,
            None,
            None,
        )
        .unwrap();
    });
    let root = Root::new();
    root.write("documents/l.rar", &data);
    let report = unpack(&root, "l.rar", None);
    assert_eq!(
        std::fs::read(root.path("documents/l/a.txt")).unwrap(),
        b"alpha"
    );
    assert!(std::fs::symlink_metadata(root.path("documents/l/passwd")).is_err());
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert_eq!(report.failed[0].1, FsError::Link);
}

#[test]
fn a_locked_rar_opens_only_with_the_right_password() {
    setup();
    let data = rar5(false, Some("şifre 123"), |b| {
        b.add_bytes(b"geheim.txt".to_vec(), b"secret".repeat(100), None, None)
            .unwrap();
    });
    let root = Root::new();
    root.write("documents/k.rar", &data);
    let fs = root.fs();
    assert!(locked(&fs, &loc(AreaId::Documents, &["k.rar"])));
    // without and with a wrong password: nothing is written, not even the folder
    for wrong in [None, Some("falsch")] {
        let report = unpack(&root, "k.rar", wrong);
        assert!(report.done.is_empty(), "{wrong:?}");
        assert!(!report.failed.is_empty());
        assert!(!root.path("documents/k").exists(), "{wrong:?}");
        if wrong.is_some() {
            // a wrong password is named as such, not as a damaged archive
            assert_eq!(
                report.failed[0].1,
                FsError::WrongPassword,
                "{:?}",
                report.failed
            );
        }
    }
    let report = unpack(&root, "k.rar", Some("şifre 123"));
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(
        std::fs::read(root.path("documents/k/geheim.txt")).unwrap(),
        b"secret".repeat(100)
    );
    // an open archive asks for nothing
    root.write("documents/o.rar", &fixture("ppmd.rar"));
    assert!(!locked(&fs, &loc(AreaId::Documents, &["o.rar"])));
}

#[test]
fn a_damaged_or_false_rar_leaves_nothing_behind() {
    let good = rar5(false, None, |b| {
        b.add_bytes(
            b"a.bin".to_vec(),
            (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect(),
            None,
            None,
        )
        .unwrap();
    });
    let mut flipped = good.clone();
    let mid = flipped.len() / 2;
    flipped[mid] ^= 0x55;
    let cases = [
        ("cut.rar", good[..good.len() / 2].to_vec()),
        ("flip.rar", flipped),
        ("zip.rar", b"PK\x03\x04 not a rar at all".to_vec()),
        ("empty.rar", Vec::new()),
    ];
    for (name, data) in cases {
        let root = Root::new();
        root.write(&format!("documents/{name}"), &data);
        let report = unpack(&root, name, None);
        assert!(!report.failed.is_empty(), "{name}");
        let folder = root.path(&format!("documents/{}", &name[..name.len() - 4]));
        // a file whose checksum failed is removed; the folder only stays with good entries
        assert!(!folder.join("a.bin").exists(), "{name}");
        assert!(
            !folder.exists() || std::fs::read_dir(&folder).unwrap().next().is_some(),
            "{name}"
        );
    }
}

#[test]
fn the_unpacker_refuses_a_wrong_call() {
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_ultar-unrar"))
        .arg("bogus")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}

#[test]
fn one_file_of_a_rar_is_taken_out_beside_it() {
    use ultar_files::fs::archive::extract_one;
    setup();
    let data = rar5(false, None, |b| {
        b.add_bytes(b"erst.txt".to_vec(), b"eins".repeat(50), None, None)
            .unwrap();
        b.add_bytes(
            "ordner/زwei.txt".as_bytes().to_vec(),
            b"zwei".repeat(50),
            None,
            None,
        )
        .unwrap();
        b.add_bytes(b"dritt.txt".to_vec(), b"drei".repeat(50), None, None)
            .unwrap();
    });
    let root = Root::new();
    root.write("documents/m.rar", &data);
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    let archive = loc(AreaId::Documents, &["m.rar"]);
    let report = extract_one(&mut job, &fs, &archive, "ordner/زwei.txt", None);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(
        std::fs::read(root.path("documents/زwei.txt")).unwrap(),
        b"zwei".repeat(50)
    );
    // nothing else: no folder of the set, no other entry
    assert!(!root.path("documents/m").exists() && !root.path("documents/ordner").exists());
    assert!(
        !root.path("documents/erst.txt").exists() && !root.path("documents/dritt.txt").exists()
    );
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    let missing = extract_one(&mut job, &fs, &archive, "fehlt.txt", None);
    assert_eq!(missing.failed[0].1, FsError::NotFound);
}

/// What the window says when an archive does not open: what helps, not "try again in a moment"
/// (seen in a virtual machine, 2026-12-26, under "needs more memory than the app may use").
#[test]
fn an_archive_that_never_opens_is_not_to_be_tried_again() {
    use ultar_files::{model::Dialog, Mode};
    use ultar_ui::widgets::Label;
    let r = Root::new();
    for (error, hint) in [
        (FsError::Memory, "files.hint.memory"),
        (FsError::BadArchive, "files.hint.bad_archive"),
    ] {
        let (mut app, _) = app(&r, Mode::Window, ultar_i18n::Lang::De, None);
        app.state.dialog = Some(Dialog::Failed(error, 1));
        app.rebuild().unwrap();
        let tree = app.ui.a11y_tree();
        let says = |wanted: &str| {
            let mut names = tree.iter().filter_map(|n| n.name.as_ref());
            names.any(|n| matches!(n, Label::Key { key, .. } if key == wanted))
        };
        assert!(says(error.key()) && says(hint), "{error:?}");
        assert!(!says("files.hint.retry"), "{error:?}");
    }
}
