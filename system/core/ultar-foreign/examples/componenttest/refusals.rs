//! A disk that takes nothing more: what an aborted unpacking left goes all the same, and a disk
//! that cannot be written to is no damaged component (G1, 25.12.2026). And the service as it is on
//! a device: not root.

use crate::device::{Device, NEW, OLD};
use crate::{check, OrFail};
use std::io::Write;
use std::path::{Path, PathBuf};
use ultar_bus::messages::foreign::Failure;
use ultar_foreign::cellrun::{CELL_CHOWN, LATE_FILES};
use ultar_foreign::component as service;
use ultar_foreign::layout::field_in;
use ultar_sys::cell::{self as sys_cell, BindMode, Namespaces};

/// The service's user on a device (`rootfs/etc/ultar/services/foreign.toml`).
const SERVICE: u32 = 844;
/// Bytes of the largest disk that is filled.
const SMALL_DISK: u64 = 1 << 30;
/// Its rights `mount` and `set_id`.
const MOUNT: u64 = 1 << 0;
const SET_ID: u64 = 1 << 8;

/// From here on what the service is on a device: its own user, four rights, root only inside its
/// cells, the strict umask. `work` and what is in it is its own then.
pub fn as_on_a_device(work: &Path) {
    let own = std::fs::read_dir(work).or_fail("the work directory");
    for at in own.flatten().map(|e| e.path()).chain([work.to_path_buf()]) {
        std::os::unix::fs::chown(&at, Some(SERVICE), Some(SERVICE)).or_fail("its folders");
    }
    let identity = ultar_sys::Identity {
        uid: SERVICE,
        gid: SERVICE,
        groups: Vec::new(),
    };
    ultar_sys::switch_identity(&identity).or_fail("the service's user");
    let kept = MOUNT | SET_ID | CELL_CHOWN | LATE_FILES;
    ultar_sys::ultar_drop_rights(!kept).or_fail("the service's rights");
    ultar_sys::ultar_id_window_cell_root(65534, 65534).or_fail("the service's ids");
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
}

/// The `n`th folder of [`fill`].
fn folder(at: &Path, n: usize) -> PathBuf {
    at.with_extension(format!("entry{n}"))
}

/// Fills the disk with the file `at` and with folders beside it, until it takes no new entry.
fn fill(device: &Device, at: &Path) {
    // (nobody runs this on a disk that is in use)
    let most = SMALL_DISK / device.block();
    check(device.room() < most, "the disk to be filled is large");
    let mut file = std::fs::File::create(at).or_fail("fill");
    let piece = vec![0x55u8; 1 << 20];
    let mut write = |blocks: u64| {
        let mut left = blocks * device.block();
        while left > 0 {
            let n = left.min(piece.len() as u64);
            file.write_all(&piece[..n as usize])?;
            left -= n;
        }
        file.sync_all()
    };
    // (the file's own tables take blocks, too, and what is refused may be too much at once: ever less)
    let mut blocks = device.room();
    while blocks > 0 {
        blocks = match write(blocks) {
            Ok(()) => blocks.min(device.room()),
            Err(_) => blocks / 2,
        };
    }
    let refused = |n: &usize| std::fs::create_dir(folder(at, *n)).is_err();
    let last = (0..most as usize).find(refused);
    check(last.is_some(), "a full disk takes new entries for ever");
}

/// Takes away what [`fill`] made.
fn unfill(at: &Path) {
    std::fs::remove_file(at).or_fail("fill");
    let _ = (0..)
        .take_while(|n| std::fs::remove_dir(folder(at, *n)).is_ok())
        .count();
}

/// What an unpacking leaves that was cut off at its very end: the whole new area, made by the
/// cell, beside the old one.
fn cut_off(device: &Device, files: usize) {
    device
        .install(&device.found(NEW, files))
        .or_fail("an area to leave behind");
    let root = &device.ctx.layout.root;
    let rename = |from: &str, to: &str| std::fs::rename(root.join(from), root.join(to));
    rename("linux", "linux.new")
        .and_then(|()| rename("linux.old", "linux"))
        .or_fail("an area left behind");
}

/// What an aborted unpacking left goes at the next start, and before the next component is
/// unpacked, from a disk that takes no new entry any more.
pub fn rest(device: &Device, files: usize) {
    let fill_at = device.work.join("fill");
    device.install(&device.found(OLD, 0)).or_fail("the old one");
    cut_off(device, files);
    fill(device, &fill_at);
    device.tidy();
    device.only(OLD, 0);
    println!("COMPONENT: a leftover on a full disk goes at the next start ok");
    unfill(&fill_at);
    cut_off(device, files);
    let next = device.found(NEW, files / 2);
    fill(device, &fill_at);
    device
        .install(&next)
        .or_fail("the next one, beside a leftover on a full disk");
    unfill(&fill_at);
    device.tidy();
    device.only(NEW, files / 2);
    println!("COMPONENT: a leftover on a full disk goes before the next installation ok");
}

/// A disk that became read-only: the component is good and stays, the area in place, too.
pub fn refused(device: &Device) {
    device.install(&device.found(OLD, 0)).or_fail("the old one");
    let found = device.found(NEW, 0);
    let own = Namespaces {
        mount: true,
        ..Namespaces::default()
    };
    sys_cell::unshare(own).or_fail("a mount tree of its own");
    sys_cell::make_mounts_private().or_fail("a mount tree of its own");
    let root = &device.ctx.layout.root;
    sys_cell::bind(root, root, BindMode::ReadOnly).or_fail("a read-only disk");
    let said = device.install(&found);
    let looked = service::newest(device.ctx, device.dir);
    sys_cell::detach(root).or_fail("the disk writable again");
    check(
        said == Err(Failure::NotWritten),
        &format!("a read-only disk: {said:?}"),
    );
    check(
        looked.is_err(),
        "a component that could not be copied is „no component“",
    );
    let area = device.ctx.layout.runtime();
    check(field_in(&area, "version") == OLD, "the area changed");
    println!("COMPONENT: a read-only disk ok");
}
