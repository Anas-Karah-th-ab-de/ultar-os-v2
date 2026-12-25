//! `componenttest` – the component „Linux-Programme“ the way the service installs it, on the
//! kernel under it (`tools/kern-test/foreign-app-kern.sh` runs it on the Ultar kernel; on
//! Linux as root it runs alone): a small Linux area as a signed component on a "drive",
//! found and checked against a key of the "device", its archive copied while its SHA-256
//! is counted, unpacked in the unpacking cell (owners kept, set-id bits, device nodes and
//! the insides of `proc` gone), put in place, replaced by a newer one and the old one
//! emptied; a component signed by an unknown key and a damaged archive change nothing.
//! A disk that is read-only or full is named as that, not as a damaged component, and what an
//! unpacking left that was cut off goes, also from a disk that is full to the last byte. On the
//! Ultar kernel all of it again as the user the service is on a device, with its three rights.
//!
//! ```text
//! componenttest --helper /bin/ultar-foreign [--work DIR] [--disk DIR]
//! ```
//!
//! `--disk`: the full disk is not only one in memory but also the one below this directory. It is
//! filled to the last byte: only for the disk of a test machine.
//!
//! Runs as root. Last line `COMPONENT: ALLES OK` or `COMPONENT: FEHLER <what>`.

use sha2::{Digest, Sha256};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use ultar_bus::messages::foreign::{Failure, Step};
use ultar_foreign::component::{self, Found};
use ultar_foreign::jobs::Ctx;
use ultar_foreign::layout::{area_ok, field_in, Layout};
use ultar_sys::cell::{self as sys_cell, BindMode, Namespaces};

fn fail(what: &str) -> ! {
    println!("COMPONENT: FEHLER {what}");
    std::thread::sleep(std::time::Duration::from_secs(1));
    std::process::exit(1);
}

fn check(ok: bool, what: &str) {
    if !ok {
        fail(what);
    }
}

/// `.or_fail(what)`: the value, or the last line `COMPONENT: FEHLER what` and the end.
trait OrFail<T> {
    fn or_fail(self, what: &str) -> T;
}

impl<T, E: std::fmt::Debug> OrFail<T> for Result<T, E> {
    fn or_fail(self, what: &str) -> T {
        self.unwrap_or_else(|e| fail(&format!("{what}: {e:?}")))
    }
}

impl<T> OrFail<T> for Option<T> {
    fn or_fail(self, what: &str) -> T {
        self.unwrap_or_else(|| fail(what))
    }
}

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
    h.set_mtime(1_700_000_000);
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
/// symbolic and a hard link, a device node, the inside of `proc` and the package state.
const ENTRIES: [Entry; 8] = [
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
];

/// The archive of a small Linux area of `version` at `archive`, with a file of `more` zeros.
fn write_area(archive: &Path, version: &str, more: usize) {
    let gz = flate2::write::GzEncoder::new(
        std::fs::File::create(archive).or_fail("archive"),
        flate2::Compression::fast(),
    );
    let mut b = tar::Builder::new(gz);
    add(&mut b, "./", tar::EntryType::Directory, 0o755, 0, b"", None);
    for d in DIRS {
        let mode = if d == "tmp/" { 0o1777 } else { 0o755 };
        add(&mut b, d, tar::EntryType::Directory, mode, 0, b"", None);
    }
    for (path, kind, mode, uid, data, link) in ENTRIES {
        add(&mut b, path, kind, mode, uid, data, link);
    }
    let zeros = vec![0u8; more];
    let file = tar::EntryType::Regular;
    add(&mut b, "usr/zeros", file, 0o644, 0, &zeros, None);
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
    b.into_inner()
        .or_fail("archive")
        .finish()
        .or_fail("archive");
}

/// A component `version` below `media/stick` signed with `key`, its area with a file of `more`
/// zeros; returns the archive.
fn component(work: &Path, version: &str, key: &str, more: usize) -> PathBuf {
    let stick = work.join("media/stick");
    std::fs::create_dir_all(&stick).or_fail("media/stick");
    let stem = format!("{}{version}-{}", component::PREFIX, std::env::consts::ARCH);
    let archive = stick.join(format!("{stem}.tar.gz"));
    write_area(&archive, version, more);
    let bytes = std::fs::read(&archive).or_fail("archive");
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let p = work.join(format!("pkg-{version}"));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(p.join("payload")).or_fail("payload");
    std::fs::write(p.join("payload/runtime.txt"), b"test").or_fail("payload");
    std::fs::write(
        p.join("manifest.toml"),
        format!(
            "id = \"{}\"\nname = \"Linux area (test)\"\nversion = \"{version}\"\narch = \"{}\"\nkind = \"data\"\n\
             publisher = \"{}\"\nsize = {}\n\n[component]\narchive = \"{stem}.tar.gz\"\nsize = {}\n\
             sha256 = \"{digest}\"\nunpacked = 65536\ncomponents = \"\"\n",
            component::ID,
            std::env::consts::ARCH,
            ultar_brand::VENDOR,
            bytes.len(),
            bytes.len()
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
    archive
}

/// The work directory with the service's root, the device's keys and a "drive"; stops
/// with the step of the kernel's file system that refuses.
fn prepare(work: &Path) {
    let _ = std::fs::remove_dir_all(work);
    for d in ["root", "keys", "media"] {
        let at = work.join(d);
        let made = std::fs::create_dir_all(&at);
        let probe = std::fs::write(at.join(".probe"), b"x");
        if made.is_err() || probe.is_err() {
            // which step of the kernel's file system refuses (a directory the disk does not take)
            let parent = std::fs::write(work.join(format!(".probe-{d}")), b"x");
            fail(&format!(
                "{}: mkdir {made:?}, a file in it {probe:?}, a file next to it {parent:?}",
                at.display()
            ));
        }
        let _ = std::fs::remove_file(at.join(".probe"));
    }
}

/// Nothing to report while a step runs.
fn quiet(_: Step, _: u8) {}

/// The newest component the device takes.
fn newest(ctx: &Ctx, dir: &Path) -> Found {
    let found = component::newest(ctx, dir).or_fail("the components cannot be looked at");
    found.or_fail("no component is found")
}

/// The component of this version.
fn named(ctx: &Ctx, dir: &Path, version: &str) -> Found {
    let arch = std::env::consts::ARCH;
    let package = format!("{}{version}-{arch}.uap", component::PREFIX);
    let found = component::newest_named(ctx, dir, &package).or_fail("a component cannot be read");
    found.or_fail("a named component is not found")
}

/// 1. a component of an unknown publisher (even a newer one) is not taken.
fn signature(ctx: &Ctx, dir: &Path, work: &Path, keys: (&str, &str)) -> Found {
    component(work, "26.04.1", keys.0, 0);
    component(work, "26.04.9", keys.1, 0);
    let found = newest(ctx, dir);
    check(
        found.manifest.version == "26.04.1",
        &format!(
            "taken: {} (the unknown key was trusted)",
            found.manifest.version
        ),
    );
    check(found.signer == "test", &format!("signer {}", found.signer));
    println!("COMPONENT: signature ok");
    found
}

/// Whether the area in place says it is `version`.
fn in_place(ctx: &Ctx, version: &str) -> bool {
    field_in(&ctx.layout.runtime(), "version") == version
}

/// 2. installed: owners kept, set-id bits, device nodes and the insides of proc gone.
fn unpacked(ctx: &Ctx, dir: &Path, found: &Found) {
    let version = component::put_in_place(ctx, found, dir, &quiet).or_fail("install");
    let area = ctx.layout.runtime();
    check(
        version == found.manifest.version && in_place(ctx, &version) && area_ok(&area),
        "the area is not in place",
    );
    let meta = |p: &str| std::fs::symlink_metadata(area.join(p)).or_fail(p);
    check(
        meta("usr/bin/hello").uid() == 0 && meta("usr").uid() == 0,
        "the area's files do not belong to root",
    );
    check(
        std::fs::metadata(&area).or_fail("the area").uid() == 0,
        "the area's root does not belong to root",
    );
    check(
        meta("home/app/owned").uid() == 1234,
        "an owner was not kept",
    );
    check(
        meta("usr/bin/su").mode() & 0o6000 == 0,
        "a set-id bit stayed",
    );
    // a hard link: one inode with two names on Linux; the Ultar kernel keeps no shared inodes
    // across its file systems and makes it a copy with the same bytes (sys_link)
    let same = std::fs::read(area.join("usr/bin/hello2")).ok()
        == std::fs::read(area.join("usr/bin/hello")).ok();
    check(
        meta("usr/bin/sh").file_type().is_symlink()
            && meta("usr/bin/hello2").file_type().is_file()
            && same,
        "links are wrong",
    );
    check(meta("tmp").mode() & 0o7777 == 0o1777, "the modes are wrong");
    check(
        !area.join("dev/null").exists() && !area.join("proc/1").exists(),
        "a device node or the inside of proc came in",
    );
    println!("COMPONENT: unpacked ok");
}

/// 3. a damaged archive (same size, other bytes) changes nothing.
fn damaged(ctx: &Ctx, dir: &Path, work: &Path, key: &str) {
    let archive = component(work, "26.04.2", key, 0);
    let found = newest(ctx, dir);
    check(
        found.manifest.version == "26.04.2",
        "the newer one is not taken",
    );
    let mut bytes = std::fs::read(&archive).or_fail("archive");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    std::fs::write(&archive, &bytes).or_fail("archive");
    let damaged = component::put_in_place(ctx, &found, dir, &quiet);
    check(
        damaged == Err(Failure::Damaged),
        &format!("damaged archive: {damaged:?}"),
    );
    check(
        in_place(ctx, "26.04.1") && !ctx.layout.root.join("linux.new").exists(),
        "a damaged archive changed the area",
    );
    println!("COMPONENT: damaged ok");
}

/// 4. replaced by a newer one; the old one is emptied (at the next start: tidy).
fn replaced(ctx: &Ctx, dir: &Path, found: &Found) {
    let version = component::put_in_place(ctx, found, dir, &quiet).or_fail("replace");
    check(
        version == found.manifest.version && in_place(ctx, &version),
        "not replaced",
    );
    check(
        ctx.layout.root.join("linux.old/usr/bin/hello").exists(),
        "the old area is not aside",
    );
    component::tidy(ctx);
    check(
        !ctx.layout.root.join("linux.old").exists(),
        "the old area stayed",
    );
    check(
        std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(1) == 0,
        "the copy stayed in the inbox",
    );
    println!("COMPONENT: replaced ok");
}

/// 5. a disk that cannot be written to is no damaged component, and the area in place stays.
fn read_only(ctx: &Ctx, dir: &Path) {
    let before = field_in(&ctx.layout.runtime(), "version");
    let found = named(ctx, dir, SMALL);
    let root = &ctx.layout.root;
    sys_cell::bind(root, root, BindMode::ReadOnly).or_fail("a read-only disk");
    let refused = component::put_in_place(ctx, &found, dir, &quiet);
    let looked = component::newest(ctx, dir);
    sys_cell::detach(root).or_fail("the disk writable again");
    check(
        refused == Err(Failure::NotWritten),
        &format!("a read-only disk: {refused:?}"),
    );
    check(
        looked.is_err(),
        "nothing could be copied, and it is „no component“",
    );
    check(in_place(ctx, &before), "a refused component changed the area");
    println!("COMPONENT: read-only disk ok");
}

/// Fills the disk with the file `at` until `spare` bytes are left; 0: to the last byte.
fn fill(at: &Path, spare: u64) {
    use std::io::Write;
    let mut rest = std::fs::File::options()
        .create(true)
        .append(true)
        .open(at)
        .or_fail("a file that fills the disk");
    let disk = at.parent().or_fail("the disk");
    for piece in [1 << 20, 1 << 16, 1 << 12, 256, 16, 1] {
        let zeros = vec![0u8; piece];
        while ultar_foreign::fault::free(disk) >= spare + piece as u64 || spare == 0 {
            if rest.write_all(&zeros).is_err() {
                break;
            }
        }
    }
}

/// What an unpacking leaves that was cut off: files, a link, a folder closed to all but its user.
fn cut_off(ctx: &Ctx) -> PathBuf {
    let new = ctx.layout.root.join("linux.new");
    for n in 0..30 {
        let d = new.join(format!("usr/share/doc/{n}"));
        std::fs::create_dir_all(&d).or_fail("a leftover");
        std::fs::write(d.join("copyright"), vec![0u8; 40 << 10]).or_fail("a leftover");
    }
    let partial = new.join("var/cache/partial");
    std::fs::create_dir_all(&partial).or_fail("a leftover");
    std::fs::write(partial.join("lock"), b"").or_fail("a leftover");
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o700))
        .or_fail("a leftover");
    if ultar_sys::euid() == 0 {
        let _ = std::os::unix::fs::chown(&partial, Some(1234), Some(1234));
    }
    new
}

/// 6. a full disk is „no space“; what an aborted unpacking left goes at the next start and before
/// the next installation, although the full disk takes no new entry (G1, 25.12.2026: 16 966
/// entries stayed, the cell that empties an area needed a new directory for its old root).
fn full(ctx: &Ctx, root: &Path) {
    let small = Ctx {
        layout: Layout::new(root),
        ..ctx.clone()
    };
    let dir = inbox(&small);
    let found = named(&small, &dir, SMALL);
    let big = named(&small, &dir, BIG);
    // (the disk may be larger than the big area)
    let rest = root.join("rest");
    fill(&rest, 2 << 20);
    let refused = component::put_in_place(&small, &big, &dir, &quiet);
    check(
        refused == Err(Failure::Space),
        &format!("a full disk: {refused:?}"),
    );
    check(
        component::leftovers(root).is_empty(),
        "what did not fit stayed",
    );
    let left = cut_off(&small);
    fill(&rest, 0);
    // (a tmpfs of Linux counts no directories: there the disk still takes one)
    let more = std::fs::create_dir(root.join("more"));
    check(
        more.is_err() || ultar_sys::ultar_rights().is_err(),
        "the disk is not full",
    );
    component::tidy(&small);
    check(!left.exists(), "at the next start the leftover stays");
    cut_off(&small);
    fill(&rest, 0);
    let next = component::put_in_place(&small, &found, &dir, &quiet);
    check(
        next == Ok(SMALL.to_owned()) && in_place(&small, SMALL),
        &format!("the next installation beside a leftover: {next:?}"),
    );
    let _ = std::fs::remove_file(&rest);
    println!("COMPONENT: full disk ok, leftovers ok");
}

/// Versions the parent signs for [`apart`]: one that fits a small disk, one that does not.
const SMALL: &str = "26.04.5";
const BIG: &str = "26.04.6";

/// The inbox directory of the test's jobs.
fn inbox(ctx: &Ctx) -> PathBuf {
    ctx.layout.ensure().or_fail("layout");
    let dir = ctx.layout.inbox().join("componenttest");
    std::fs::create_dir_all(&dir).or_fail("inbox");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).or_fail("inbox");
    dir
}

/// From here on what the service is on a device (`rootfs/etc/ultar/services/foreign.toml`): its
/// own user, three rights, root only inside its cells, the strict umask.
fn as_on_a_device() {
    let identity = ultar_sys::Identity {
        uid: SERVICE,
        gid: SERVICE,
        groups: Vec::new(),
    };
    ultar_sys::switch_identity(&identity).or_fail("the service's user");
    let kept = (1 << 0) | (1 << 8) | ultar_foreign::cellrun::CELL_CHOWN;
    ultar_sys::ultar_drop_rights(!kept).or_fail("the service's rights");
    ultar_sys::ultar_id_window_cell_root(65534, 65534).or_fail("the service's ids");
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
}

/// The service's user on a device.
const SERVICE: u32 = 844;

/// A part in a process of its own (`--part`): as root the disks that refuse, as the service's user an
/// installation and a replacement before them.
fn apart(ctx: &Ctx, part: &str, disk: Option<&Path>) {
    if part == "service" {
        as_on_a_device();
    }
    let dir = inbox(ctx);
    if part == "service" {
        unpacked(ctx, &dir, &named(ctx, &dir, "26.04.1"));
        replaced(ctx, &dir, &named(ctx, &dir, "26.04.3"));
    }
    let own = Namespaces {
        mount: true,
        ..Namespaces::default()
    };
    sys_cell::unshare(own).or_fail("a mount tree of its own");
    sys_cell::make_mounts_private().or_fail("a mount tree of its own");
    read_only(ctx, &dir);
    let small = ctx.layout.root.join("small");
    std::fs::create_dir(&small).or_fail("a small disk");
    sys_cell::mount_tmpfs(&small, "size=4194304,mode=0755").or_fail("a small disk");
    full(ctx, &small);
    sys_cell::detach(&small).or_fail("the small disk away");
    if let Some(disk) = disk {
        full(ctx, disk);
    }
}

/// A folder that belongs to `user`.
fn folder(at: &Path, user: u32) {
    let _ = std::fs::remove_dir_all(at);
    std::fs::create_dir_all(at).or_fail("a folder");
    std::os::unix::fs::chown(at, Some(user), Some(user)).or_fail("a folder");
}

/// Runs a part, with the words it was started with, as `user`; ends when it fails.
fn run_part(words: &[String], part: &str, disk: Option<&Path>, user: u32) {
    println!("COMPONENT: as {part}");
    if let Some(disk) = disk {
        folder(disk, user);
    }
    let me = std::env::current_exe().or_fail("this program");
    let ended = std::process::Command::new(me)
        .args(["--part", part])
        .args(words)
        .status()
        .or_fail("a part");
    check(ended.success(), &format!("as {part}: {ended}"));
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let arg = |name: &str| {
        words
            .iter()
            .position(|w| w == name)
            .and_then(|i| words.get(i + 1))
            .cloned()
    };
    let helper = PathBuf::from(arg("--helper").unwrap_or_else(|| fail("--helper fehlt")));
    let work = PathBuf::from(arg("--work").unwrap_or_else(|| "/data/componenttest".into()));
    let (part, disk) = (arg("--part"), arg("--disk").map(PathBuf::from));
    let service = work.join("service");
    let ctx = Ctx {
        layout: Layout::new(&match part.as_deref() {
            Some("service") => service.clone(),
            _ => work.join("root"),
        }),
        helper,
        sources: vec![work.join("media")],
        trusted: work.join("keys"),
        room: std::path::Path::new("/").join(ultar_foreign::memory::ROOM),
    };
    if let Some(part) = part {
        return apart(&ctx, &part, disk.as_deref());
    }
    prepare(&work);
    let (secret, public) = ultar_pkg::keygen();
    let (stranger, _) = ultar_pkg::keygen();
    std::fs::write(work.join("keys/test.ed25519"), public).or_fail("key");
    let dir = inbox(&ctx);
    let found = signature(&ctx, &dir, &work, (&secret, &stranger));
    unpacked(&ctx, &dir, &found);
    damaged(&ctx, &dir, &work, &secret);
    component(&work, "26.04.3", &secret, 0);
    replaced(&ctx, &dir, &newest(&ctx, &dir));
    component(&work, SMALL, &secret, 0);
    component(&work, BIG, &secret, 6 << 20);
    run_part(&words, "root", disk.as_deref(), 0);
    if ultar_sys::ultar_rights().is_ok() {
        folder(&service, SERVICE);
        run_part(&words, "service", disk.as_deref(), SERVICE);
    }
    let _ = std::fs::remove_dir_all(&work);
    println!("COMPONENT: ALLES OK");
}
