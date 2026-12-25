//! Target `archives`: the archives Files opens (`apps/ultar-files/src/fs/archive.rs` and
//! `archive_more.rs`, compiled unchanged by `ultar-fuzz-files`): `.zip`, `.7z` and `.tar`, plain
//! and packed with gzip, xz, zstd and bzip2 – from downloads, sticks, mail. RAR has a target of its
//! own.
//!
//! The input is the ending of the file's name and the file. It is asked for a password, listed and
//! unpacked with one, as Files does it, into a folder of this process below the temporary
//! directory; nothing may come to lie anywhere else. What is unpacked is bounded: a few bytes may
//! say "the same byte a thousand million times", and that is no fault.

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use ultar_fuzz_files::fs::archive::{extract_with, pack, How, PackFormat};
use ultar_fuzz_files::fs::archive_more::{list, locked};
use ultar_fuzz_files::fs::copy::{Cancel, Job, Progress};
use ultar_fuzz_files::fs::{AreaId, Fs, Loc};

/// Largest archive tried, and most bytes unpacked from one.
const LARGEST: usize = 32 << 10;
const MOST: u64 = 32 << 20;
/// What the name of the archive ends in: the first byte of the input chooses.
const ENDINGS: [&str; 7] = [
    "zip", "7z", "tar", "tar.gz", "tar.xz", "tar.zst", "tar.bz2",
];
/// The areas Files finds (`AREAS`), and the one it works in here.
const AREAS: [&str; 3] = ["documents", "downloads", "trash"];

fn root() -> &'static PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("ultar-fuzz-archives-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for area in AREAS {
            // (without it `run` finds no folder to write into and looks at nothing)
            let _ = std::fs::create_dir_all(root.join(area));
        }
        root
    })
}

/// The names in the folder `dir`.
fn names(dir: &std::path::Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn at(name: &str) -> Loc {
    let docs = Loc::root(AreaId::Documents);
    docs.child(name).unwrap_or(docs)
}

/// Empties the folder it works in.
fn tidy(docs: &std::path::Path) {
    for name in names(docs) {
        let path = docs.join(name);
        if std::fs::remove_dir_all(&path).is_err() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Looks into and unpacks `data` as Files does.
pub fn run(data: &[u8]) {
    let Some((ending, archive)) = data.split_first().filter(|(_, a)| a.len() <= LARGEST) else {
        return;
    };
    let docs = root().join("documents");
    let name = format!("a.{}", ENDINGS[usize::from(*ending) % ENDINGS.len()]);
    if std::fs::write(docs.join(&name), archive).is_err() {
        return;
    }
    let (fs, place) = (Fs::open(root()), at(&name));
    let _ = (locked(&fs, &place), list(&fs, &place));
    let cancel = Cancel::default();
    let enough = cancel.clone();
    let mut sink = |p: Progress| {
        if p.done_bytes > MOST {
            enough.cancel();
        }
    };
    let mut job = Job::new(&fs, cancel, &mut sink);
    let _ = extract_with(&mut job, &fs, &place, Some("x"));
    assert_eq!(names(root()), AREAS, "something lies beside the areas");
    for area in &AREAS[1..] {
        assert!(names(&root().join(area)).is_empty(), "something in {area}");
    }
    let made = names(&docs);
    assert!(made.len() <= 2, "more than one new folder: {made:?}");
    tidy(&docs);
}

/// A folder with a few files, packed in every way: by Files itself, and the tar forms it only
/// reads.
pub fn seeds() -> Vec<Vec<u8>> {
    let docs = root().join("documents");
    let folder = docs.join("Reise");
    let write = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        let made = path.parent().map(std::fs::create_dir_all);
        let _ = made.map(|_| std::fs::write(path, bytes));
    };
    write("a.txt", b"alpha");
    write("\u{639}/leer.txt", b"");
    write("b.bin", &b"gamma\n".repeat(300));
    let fs = Fs::open(root());
    let mut out = Vec::new();
    let ways = [
        (0, PackFormat::Zip, None),
        (0, PackFormat::Zip, Some("x")),
        (1, PackFormat::SevenZ, None),
        (1, PackFormat::SevenZ, Some("x")),
        (5, PackFormat::TarZst, None),
    ];
    for (ending, format, password) in ways {
        let name = format!("s.{}", ENDINGS[usize::from(ending)]);
        let mut sink = |_: Progress| {};
        let mut job = Job::new(&fs, Cancel::default(), &mut sink);
        let how = How {
            format,
            password: password.map(str::to_owned),
            part: None,
        };
        let from = Loc::root(AreaId::Documents);
        pack(&mut job, &fs, &[at("Reise")], (&from, &name), &how);
        let archive = std::fs::read(docs.join(&name)).unwrap_or_default();
        out.push([&[ending][..], &archive].concat());
        let _ = std::fs::remove_file(docs.join(&name));
    }
    tidy(&docs);
    out.extend(tars());
    out
}

/// A tar file as it is and packed with gzip, xz and bzip2.
fn tars() -> Vec<Vec<u8>> {
    let mut tar = tar::Builder::new(Vec::new());
    let files: [(&str, &[u8]); 2] = [("top/a.txt", b"alpha"), ("top/b/c.txt", &[7; 2000])];
    for (name, data) in files {
        let mut head = tar::Header::new_gnu();
        head.set_size(data.len() as u64);
        head.set_mode(0o644);
        head.set_cksum();
        let _ = tar.append_data(&mut head, name, data);
    }
    let tar = tar.into_inner().unwrap_or_default();
    let mut gz = flate2::write::GzEncoder::new(vec![3], flate2::Compression::fast());
    let _ = gz.write_all(&tar);
    let how = lzma_rust2::XzOptions::with_preset(1);
    let xz = lzma_rust2::XzWriter::new(vec![4], how).and_then(|mut xz| {
        xz.write_all(&tar)?;
        xz.finish()
    });
    let mut bz = bzip2::write::BzEncoder::new(vec![6], bzip2::Compression::fast());
    let _ = bz.write_all(&tar);
    vec![
        gz.finish().unwrap_or_default(),
        xz.unwrap_or_default(),
        bz.finish().unwrap_or_default(),
        [vec![2], tar].concat(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_unpack_whole() {
        let seeds = seeds();
        assert_eq!(seeds.len(), 9);
        for seed in seeds {
            let name = format!("a.{}", ENDINGS[usize::from(seed[0])]);
            let docs = root().join("documents");
            std::fs::write(docs.join(&name), &seed[1..]).unwrap();
            let fs = Fs::open(root());
            // (a locked 7z names its files only with the password: Files asks for it first)
            let named = list(&fs, &at(&name)).is_ok_and(|found| !found.entries.is_empty());
            assert!(named || locked(&fs, &at(&name)), "{name}");
            let mut sink = |_: Progress| {};
            let mut job = Job::new(&fs, Cancel::default(), &mut sink);
            let report = extract_with(&mut job, &fs, &at(&name), Some("x"));
            assert!(report.failed.is_empty() && report.done.len() == 1, "{name}: {report:?}");
            tidy(&docs);
            run(&seed);
        }
    }
}
