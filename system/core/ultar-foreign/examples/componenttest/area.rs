//! The Linux areas of the test: made as a signed component, and looked at afterwards.
//!
//! With `files` beyond 0 an area holds that many files more, which follow from its version and
//! their number alone: `tools/kern-test/auspacken.py` knows them by the same rule when it reads a
//! disk after a power cut.

use crate::{fail, OrFail};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use ultar_foreign::component;

/// The time of every entry, in seconds.
const TIME: u64 = 1_700_000_000;

/// One entry of the area's archive.
fn add(
    b: &mut tar::Builder<impl std::io::Write>,
    path: &str,
    kind: tar::EntryType,
    mode: u32,
    uid: u64,
    data: &[u8],
    link: Option<&str>,
) {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(kind);
    h.set_mode(mode);
    h.set_uid(uid);
    h.set_gid(uid);
    h.set_mtime(TIME);
    h.set_size(data.len() as u64);
    if let Some(l) = link {
        h.set_link_name(l).or_fail("tar link");
    }
    h.set_cksum();
    b.append_data(&mut h, path, data).or_fail("tar entry");
}

/// The directories of the test area.
const DIRS: [&str; 11] = [
    "usr/",
    "usr/bin/",
    "etc/",
    "var/",
    "var/lib/",
    "var/lib/dpkg/",
    "proc/",
    "dev/",
    "tmp/",
    "home/",
    "home/app/",
];

/// One entry: path, kind, mode, owner, content, link target.
type Entry = (
    &'static str,
    tar::EntryType,
    u32,
    u64,
    &'static [u8],
    Option<&'static str>,
);

/// The other entries of the test area: an owned file, a program, a set-id program, a
/// symbolic and a hard link, a device node, the inside of `proc`, the package state, and a folder
/// closed to all but its user.
const ENTRIES: [Entry; 10] = [
    (
        "home/app/owned",
        tar::EntryType::Regular,
        0o644,
        1234,
        b"x",
        None,
    ),
    (
        "usr/bin/hello",
        tar::EntryType::Regular,
        0o755,
        0,
        b"#!/bin/sh\necho hello\n",
        None,
    ),
    (
        "usr/bin/su",
        tar::EntryType::Regular,
        0o4755,
        0,
        b"#!/bin/sh\n",
        None,
    ),
    (
        "usr/bin/sh",
        tar::EntryType::Symlink,
        0o777,
        0,
        b"",
        Some("hello"),
    ),
    (
        "usr/bin/hello2",
        tar::EntryType::Link,
        0o755,
        0,
        b"",
        Some("usr/bin/hello"),
    ),
    ("dev/null", tar::EntryType::Char, 0o666, 0, b"", None),
    ("proc/1/mem", tar::EntryType::Regular, 0o600, 0, b"x", None),
    (
        "var/lib/dpkg/status",
        tar::EntryType::Regular,
        0o644,
        0,
        b"",
        None,
    ),
    (
        "home/closed/",
        tar::EntryType::Directory,
        0o700,
        1234,
        b"",
        None,
    ),
    (
        "home/closed/lock",
        tar::EntryType::Regular,
        0o600,
        1234,
        b"x",
        None,
    ),
];

/// Where the many files lie.
const MANY: &str = "usr/share/many";

/// File `i` of the many: every second one in one large folder, the others 50 to a folder.
fn path_of(i: usize) -> String {
    match i % 2 {
        0 => format!("{MANY}/large/file{i:05}"),
        _ => format!("{MANY}/d{:03}/file{i:05}", i / 100),
    }
}

/// Its bytes in an area of `version`: up to 12 KiB, now and then 2.5 MiB (what the kernel stores in
/// pieces).
fn bytes_of(version: &str, i: usize) -> Vec<u8> {
    let size = if i % 400 == 7 {
        5 << 19
    } else {
        i * 7919 % 12289
    };
    format!("{version} {i:05}\n")
        .bytes()
        .cycle()
        .take(size)
        .collect()
}

/// Its mode and its owner.
fn attributes_of(i: usize) -> (u32, u32) {
    let mode = if i.is_multiple_of(10) { 0o755 } else { 0o644 };
    (mode, if i.is_multiple_of(7) { 1234 } else { 0 })
}

/// The many files and, for every 25th, a link to it.
fn add_many(b: &mut tar::Builder<impl std::io::Write>, version: &str, files: usize) {
    use tar::EntryType as Kind;
    if files == 0 {
        return;
    }
    let folders = (0..=files / 100).map(|n| format!("{MANY}/d{n:03}/"));
    let top = [
        "usr/share/".into(),
        format!("{MANY}/"),
        format!("{MANY}/large/"),
    ];
    for d in top.into_iter().chain(folders) {
        add(b, &d, Kind::Directory, 0o755, 0, b"", None);
    }
    for i in 0..files {
        let (mode, uid) = attributes_of(i);
        let data = bytes_of(version, i);
        add(b, &path_of(i), Kind::Regular, mode, uid.into(), &data, None);
        if i.is_multiple_of(25) {
            let to = format!("/{}", path_of(i));
            let at = format!("{MANY}/link{i:05}");
            add(b, &at, Kind::Symlink, 0o777, 0, b"", Some(&to));
        }
    }
}

/// The archive of a small Linux area of `version` at `archive`.
fn write_area(archive: &Path, version: &str, files: usize) {
    let gz = flate2::write::GzEncoder::new(
        std::fs::File::create(archive).or_fail("archive"),
        flate2::Compression::fast(),
    );
    let mut b = tar::Builder::new(std::io::BufWriter::with_capacity(1 << 20, gz));
    add(&mut b, "./", tar::EntryType::Directory, 0o755, 0, b"", None);
    for d in DIRS {
        let mode = if d == "tmp/" { 0o1777 } else { 0o755 };
        add(&mut b, d, tar::EntryType::Directory, mode, 0, b"", None);
    }
    for (path, kind, mode, uid, data, link) in ENTRIES {
        add(&mut b, path, kind, mode, uid, data, link);
    }
    let runtime = format!(
        "version={version}\nsuite=test\narch={}\ncomponents=\n",
        std::env::consts::ARCH
    );
    let kind = tar::EntryType::Regular;
    add(
        &mut b,
        "etc/ultar-runtime",
        kind,
        0o644,
        0,
        runtime.as_bytes(),
        None,
    );
    add_many(&mut b, version, files);
    let gz = b.into_inner().or_fail("archive").into_inner();
    gz.or_fail("archive").finish().or_fail("archive");
}

/// What a component says about its archive beside the archive itself.
pub struct Says<'a> {
    pub version: &'a str,
    pub components: &'a str,
    pub android: &'a str,
}

/// The digest and the size of the file at `path`.
fn digest(path: &Path) -> (String, u64) {
    let (mut hash, mut size) = (Sha256::new(), 0);
    let mut file = std::fs::File::open(path).or_fail("archive");
    let mut piece = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut piece).or_fail("archive");
        if n == 0 {
            break;
        }
        hash.update(&piece[..n]);
        size += n as u64;
    }
    let hex = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (hex, size)
}

/// Signs the component `says` for the archive that lies below `media/stick` already, with `key`.
pub fn sign(work: &Path, says: &Says, key: &str, name: &str) {
    let stick = work.join("media/stick");
    let version = says.version;
    let stem = format!("{}{version}-{}", component::PREFIX, std::env::consts::ARCH);
    let (digest, size) = digest(&stick.join(format!("{stem}.tar.gz")));
    let p = work.join(format!("pkg-{name}"));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(p.join("payload")).or_fail("payload");
    std::fs::write(p.join("payload/runtime.txt"), b"test").or_fail("payload");
    std::fs::write(
        p.join("manifest.toml"),
        format!(
            "id = \"{}\"\nname = \"Linux area (test)\"\nversion = \"{version}\"\narch = \"{}\"\nkind = \"data\"\n\
             publisher = \"{}\"\nsize = {size}\n\n[component]\narchive = \"{stem}.tar.gz\"\nsize = {size}\n\
             sha256 = \"{digest}\"\nunpacked = 65536\ncomponents = \"{}\"\nandroid = \"{}\"\n",
            component::ID,
            std::env::consts::ARCH,
            ultar_brand::VENDOR,
            says.components,
            says.android,
        ),
    )
    .or_fail("manifest");
    ultar_pkg::pack_and_sign(
        &p.join("manifest.toml"),
        &p.join("payload"),
        &stick.join(format!("{stem}.uap")),
        key,
    )
    .or_fail("sign");
}

/// A component `version` below `media/stick` signed with `key`; returns the archive.
pub fn component(work: &Path, version: &str, key: &str, name: &str, files: usize) -> PathBuf {
    let stick = work.join("media/stick");
    std::fs::create_dir_all(&stick).or_fail("media/stick");
    let stem = format!("{}{version}-{}", component::PREFIX, std::env::consts::ARCH);
    let archive = stick.join(format!("{stem}.tar.gz"));
    write_area(&archive, version, files);
    let says = Says {
        version,
        components: "",
        android: "",
    };
    sign(work, &says, key, name);
    archive
}

/// Stops with the first of the many files in `area` that is not what the archive of `version`
/// holds: its bytes, its mode, its owner, its time, the links.
pub fn whole(area: &Path, version: &str, files: usize) {
    for i in 0..files {
        let at = area.join(path_of(i));
        let wrong = |what: &str| fail(&format!("{} of {version}: {what}", at.display()));
        let meta = std::fs::symlink_metadata(&at).or_fail(&path_of(i));
        if (meta.mode() & 0o7777, meta.uid()) != attributes_of(i) {
            wrong("mode or owner");
        }
        if meta.mtime() != TIME as i64 {
            wrong("time");
        }
        if std::fs::read(&at).or_fail(&path_of(i)) != bytes_of(version, i) {
            wrong("bytes");
        }
        let link = area.join(format!("{MANY}/link{i:05}"));
        let to = PathBuf::from(format!("/{}", path_of(i)));
        if i.is_multiple_of(25) && std::fs::read_link(&link).ok() != Some(to) {
            wrong("link");
        }
    }
}
