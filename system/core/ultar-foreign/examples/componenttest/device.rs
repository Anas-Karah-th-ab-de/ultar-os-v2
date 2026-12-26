//! A device whose power is cut, one without room, and how long an area takes
//! (`tools/kern-test/auspacken.sh`).

use crate::area::{component, sign, whole, Says};
use crate::{check, fail, newest, quiet, OrFail};
use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::time::Instant;
use ultar_bus::messages::foreign::{Failure, Step};
use ultar_foreign::component::{self as service, Found};
use ultar_foreign::jobs::Ctx;
use ultar_foreign::layout::{area_ok, field_in};
use ultar_sys::machine::disk_flushes;

/// The version of the area that is there, and of the one that takes its place.
pub const OLD: &str = "26.04.1";
pub const NEW: &str = "26.04.3";

/// The folder of the job in the inbox, `0755` whatever the umask, as the service makes it: root of the
/// unpacking cell enters it as nobody (with the service's 077 it opened no archive there).
pub fn job_folder(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)))
        .or_fail("inbox");
}

/// The service's places and the person's drive, and the key their components are signed with.
pub struct Device<'a> {
    pub ctx: &'a Ctx,
    /// The folder of the job in the inbox.
    pub dir: &'a Path,
    pub work: &'a Path,
    pub key: &'a str,
}

impl Device<'_> {
    /// A component of `version` with `files` more files, as the service finds it.
    pub fn found(&self, version: &str, files: usize) -> Found {
        component(self.work, version, self.key, version, files);
        let found = newest(self.ctx, self.dir);
        check(found.manifest.version == version, "another component");
        found
    }

    pub fn install(&self, found: &Found) -> Result<String, Failure> {
        service::put_in_place(self.ctx, found, self.dir, &quiet)
    }

    /// A line for who reads the disk's writes: what came before it was done by then.
    fn mark(&self, text: &str) {
        let mut file = std::fs::File::create(self.work.join(text)).or_fail("mark");
        file.write_all(format!("{text}\n").repeat(20).as_bytes())
            .or_fail("mark");
        file.sync_all().or_fail("mark");
        println!("COMPONENT: {text}");
    }

    /// Blocks nobody has, after everything given back is free.
    pub fn room(&self) -> u64 {
        let root = std::fs::File::open(&self.ctx.layout.root).or_fail("root");
        rustix::fs::syncfs(&root).or_fail("sync");
        rustix::fs::fstatvfs(&root).or_fail("statvfs").f_bavail
    }

    /// The bytes of a block. (Which size a small disk gets is a matter of the computer that made it:
    /// 4096 taken for granted asked for four times the room there was, CI 26.12.2026.)
    pub fn block(&self) -> u64 {
        let root = &self.ctx.layout.root;
        rustix::fs::statvfs(root).or_fail("statvfs").f_frsize
    }

    /// What the start of the service removes.
    pub fn tidy(&self) {
        service::tidy(self.ctx, &service::leftovers(&self.ctx.layout));
        job_folder(self.dir);
    }

    /// The area under its name is the one of `version`, whole, and nothing is beside it.
    pub fn only(&self, version: &str, files: usize) {
        let area = self.ctx.layout.runtime();
        check(
            area_ok(&area) && field_in(&area, "version") == version,
            "another area",
        );
        whole(&area, version, files);
        let left = service::leftovers(&self.ctx.layout);
        let left: Vec<_> = left.iter().filter(|at| *at != self.dir).collect();
        check(left.is_empty(), &format!("left behind: {left:?}"));
        let copies = std::fs::read_dir(self.dir).map_or(0, |d| d.count());
        check(copies == 0, "a copy stayed in the inbox");
    }
}

/// An area is replaced by a new one; the disk's writes are kept, and any of them may have been the
/// last.
pub fn replace(device: &Device, files: usize) {
    device
        .install(&device.found(OLD, files))
        .or_fail("the old one");
    device.mark("MARK-OLD");
    device
        .install(&device.found(NEW, files))
        .or_fail("the new one");
    device.mark("MARK-NEW");
    device.tidy();
    device.mark("MARK-END");
}

/// The next start of the service on such a disk: what it does before anybody asks, then the
/// leftovers. The old area or the new one is there, whole; `none`: perhaps none yet.
pub fn start_again(device: &Device, files: usize) {
    let layout = &device.ctx.layout;
    let root = &layout.root;
    let had = root.join("linux").exists() || root.join("linux.old").exists();
    service::recover(layout);
    check(layout.runtime_installed() == had, "no area after the start");
    device.tidy();
    match layout.runtime_version().as_str() {
        "" => check(
            !had && service::leftovers(layout).len() == 1,
            "half an area",
        ),
        version => device.only(version, files),
    }
    println!(
        "COMPONENT: started with area \"{}\"",
        layout.runtime_version()
    );
}

/// The start between the two renames: the old area has no name, the new one is all there.
pub fn between(device: &Device, files: usize) {
    let layout = &device.ctx.layout;
    let version = layout.runtime_version();
    std::fs::rename(layout.runtime(), layout.root.join("linux.old")).or_fail("rename");
    for d in ["usr/bin", "var/lib/dpkg", "etc"] {
        std::fs::create_dir_all(layout.root.join("linux.new").join(d)).or_fail("linux.new");
    }
    start_again(device, files);
    check(
        layout.runtime_version() == version,
        "another area came back",
    );
    println!("COMPONENT: between the renames ok");
}

/// There is never room for the new area, whatever it is that does not fit: that is said, the old
/// one stays, and nothing of the new one is left; then there is room again.
pub fn no_room(device: &Device, files: usize) {
    device.install(&device.found(OLD, 0)).or_fail("the old one");
    let found = device.found(NEW, files);
    let block = device.block();
    let archive = found.manifest.component.size.div_ceil(block);
    let fill = device.work.join("fill");
    for spare in [0, 1, 2, 3, 6, 40, 400, 2000] {
        let _ = std::fs::remove_file(&fill);
        let blocks = device.room().saturating_sub(archive + spare);
        let mut file = std::fs::File::create(&fill).or_fail("fill");
        let piece = vec![0x55u8; 1 << 20];
        let mut left = blocks * block;
        while left > 0 {
            let n = left.min(piece.len() as u64);
            file.write_all(&piece[..n as usize]).or_fail("fill");
            left -= n;
        }
        file.sync_all().or_fail("fill");
        drop(file);
        let before = device.room();
        let said = device.install(&found);
        check(
            said == Err(Failure::Space),
            &format!("{spare} blocks: {said:?}"),
        );
        device.only(OLD, 0);
        let after = device.room();
        check(
            after + 2 >= before,
            &format!("{spare} blocks: {before} free, then {after}"),
        );
        println!("COMPONENT: no room ({before} blocks for {archive} and an area) ok");
    }
    std::fs::remove_file(&fill).or_fail("fill");
    device.install(&found).or_fail("with room again");
    device.tidy();
    device.only(NEW, files);
}

/// How long an area takes: one of `files` files, or the archive of a real one on the drive already.
pub fn time(device: &Device, files: usize, real: Option<Says>) {
    let found = match real {
        None => device.found(NEW, files),
        Some(says) => {
            sign(device.work, &says, device.key, "real");
            newest(device.ctx, device.dir)
        }
    };
    let steps = RefCell::new(Vec::new());
    let (start, flushed) = (Instant::now(), disk_flushes());
    let progress = |step, percent| {
        if step == Step::Install {
            steps.borrow_mut().push((percent, start.elapsed()));
        }
    };
    let done = service::put_in_place(device.ctx, &found, device.dir, &progress);
    let (all, flushed) = (start.elapsed(), disk_flushes() - flushed);
    done.or_fail("install");
    let at = |percent| match steps.borrow().iter().find(|(p, _)| *p == percent) {
        Some((_, at)) => *at,
        None => fail("a step is missing"),
    };
    println!(
        "COMPONENT: time {} ms: copy {}, unpack {}, name {}; {flushed} flushes",
        all.as_millis(),
        at(35).as_millis(),
        (at(95) - at(35)).as_millis(),
        (all - at(95)).as_millis()
    );
}
