//! `componenttest` – the component „Linux-Programme“ the way the service installs it, on the kernel
//! under it (`tools/kern-test/foreign-app-kern.sh` runs it on the Ultar kernel; on Linux as root it
//! runs alone): a small Linux area as a signed component on a "drive", found and checked against a
//! key of the "device", its archive copied while its SHA-256 is counted, unpacked in the unpacking
//! cell (owners kept, set-id bits, device nodes and the insides of `proc` gone), put in place,
//! replaced by a newer one and the old one emptied; a component signed by an unknown key and a
//! damaged archive change nothing.
//!
//! ```text
//! componenttest --helper /bin/ultar-foreign [--work DIR] [--files N] [--do WHAT] [--as-service]
//! ```
//!
//! `WHAT` is one of the parts of `tools/kern-test/auspacken.sh` instead ([`device`]): `replace`,
//! `start` (what a power cut left in `DIR`), `between`, `room`, `time`; for `time` the archive of a
//! real area may lie on the "drive" already (`--version V --components C --android A`). Or one of
//! [`refusals`]: `rest` (what an aborted unpacking left on a disk that is full), `refused` (a disk
//! that became read-only).
//!
//! `--as-service` (the Ultar kernel): all of it as the user the service is on a device, with its
//! rights and its umask. Until 25.12.2026 the test ran as root alone.
//!
//! Runs as root. Last line `COMPONENT: ALLES OK` or `COMPONENT: FEHLER <what>`.

mod area;
mod device;
mod refusals;

use area::component;
use device::Device;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use ultar_bus::messages::foreign::{Failure, Step};
use ultar_foreign::component::{self as service, Found};
use ultar_foreign::jobs::Ctx;
use ultar_foreign::layout::{area_ok, field_in, Layout};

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
    let found = service::newest(ctx, dir).or_fail("the components cannot be looked at");
    found.or_fail("the component is not found")
}

/// 1. a component of an unknown publisher (even a newer one) is not taken.
fn signature(ctx: &Ctx, dir: &Path, work: &Path, keys: (&str, &str)) -> Found {
    component(work, "26.04.1", keys.0, "one", 0);
    component(work, "26.04.9", keys.1, "stranger", 0);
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

/// 2. installed: owners kept, set-id bits, device nodes and the insides of proc gone.
fn unpacked(ctx: &Ctx, dir: &Path, found: &Found) {
    let version = service::put_in_place(ctx, found, dir, &quiet).or_fail("install");
    let area = ctx.layout.runtime();
    check(
        version == "26.04.1" && area_ok(&area) && field_in(&area, "version") == "26.04.1",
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
    let archive = component(work, "26.04.2", key, "two", 0);
    let found = newest(ctx, dir);
    check(
        found.manifest.version == "26.04.2",
        "the newer one is not taken",
    );
    let mut bytes = std::fs::read(&archive).or_fail("archive");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    std::fs::write(&archive, &bytes).or_fail("archive");
    let damaged = service::put_in_place(ctx, &found, dir, &quiet);
    check(
        damaged == Err(Failure::Damaged),
        &format!("damaged archive: {damaged:?}"),
    );
    let area = ctx.layout.runtime();
    check(
        field_in(&area, "version") == "26.04.1" && !ctx.layout.root.join("linux.new").exists(),
        "a damaged archive changed the area",
    );
    println!("COMPONENT: damaged ok");
}

/// 4. replaced by a newer one; the old one is emptied (at the next start: tidy).
fn replaced(ctx: &Ctx, dir: &Path, work: &Path, key: &str) {
    component(work, "26.04.3", key, "three", 0);
    let found = newest(ctx, dir);
    let version = service::put_in_place(ctx, &found, dir, &quiet).or_fail("replace");
    let area = ctx.layout.runtime();
    check(
        version == "26.04.3" && field_in(&area, "version") == "26.04.3",
        "not replaced",
    );
    check(
        ctx.layout.root.join("linux.old/usr/bin/hello").exists(),
        "the old area is not aside",
    );
    service::tidy(ctx, &service::leftovers(&ctx.layout));
    job_folder(dir);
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

/// The folder of a job in the inbox as the service makes it: open to the cell's root whatever the
/// umask.
fn job_folder(dir: &Path) {
    std::fs::create_dir_all(dir).or_fail("inbox");
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).or_fail("inbox");
}

/// The parts for a device: a power cut, no room, the time ([`device`]).
fn on_a_device(what: &str, device: &Device, files: usize, real: Option<area::Says>) {
    match what {
        "replace" => device::replace(device, files),
        "start" => device::start_again(device, files),
        "between" => device::between(device, files),
        "room" => device::no_room(device, files),
        "time" => device::time(device, files, real),
        "rest" => refusals::rest(device, files),
        "refused" => refusals::refused(device),
        _ => fail("--do"),
    }
}

/// The four steps on a kernel whatever it runs on.
fn install(ctx: &Ctx, dir: &Path, work: &Path, secret: &str) {
    let (stranger, _) = ultar_pkg::keygen();
    let found = signature(ctx, dir, work, (secret, &stranger));
    unpacked(ctx, dir, &found);
    damaged(ctx, dir, work, secret);
    replaced(ctx, dir, work, secret);
    let _ = std::fs::remove_dir_all(work);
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
    let what = arg("--do").unwrap_or_default();
    let files = arg("--files").map_or(0, |n| n.parse().or_fail("--files"));
    let real = arg("--version");
    // (what a cut left behind, and a real archive, are to stay)
    if !["start", "between"].contains(&what.as_str()) && real.is_none() {
        prepare(&work);
    }
    if words.iter().any(|w| w == "--as-service") {
        refusals::as_on_a_device(&work);
    }
    let (secret, public) = ultar_pkg::keygen();
    std::fs::create_dir_all(work.join("keys")).or_fail("keys");
    std::fs::write(work.join("keys/test.ed25519"), public).or_fail("key");
    let ctx = Ctx {
        layout: Layout::new(&work.join("root")),
        helper,
        sources: vec![work.join("media")],
        trusted: work.join("keys"),
        room: std::path::Path::new("/").join(ultar_foreign::memory::ROOM),
    };
    ctx.layout.ensure().or_fail("layout");
    let dir = ctx.layout.inbox().join("componenttest");
    job_folder(&dir);
    if what.is_empty() {
        install(&ctx, &dir, &work, &secret);
    } else {
        let device = Device {
            ctx: &ctx,
            dir: &dir,
            work: &work,
            key: &secret,
        };
        let (components, android) = (arg("--components"), arg("--android"));
        let says = real.as_deref().map(|version| area::Says {
            version,
            components: components.as_deref().unwrap_or(""),
            android: android.as_deref().unwrap_or(""),
        });
        on_a_device(&what, &device, files, says);
    }
    println!("COMPONENT: ALLES OK");
}
