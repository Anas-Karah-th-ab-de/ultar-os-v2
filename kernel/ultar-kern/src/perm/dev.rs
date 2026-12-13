//! Device nodes below `/dev`: owner, group and mode like Linux' devtmpfs, the Linux device numbers,
//! and the gate of opening one (see the module above).

use super::{allows, of, subject, Attr};
use crate::cred::Cred;
use crate::fs;
use crate::isolation::rights::Rights;
use crate::syscall::with;

const ENOENT: i64 = 2;
const EACCES: i64 = 13;

/// Whether `path` is a device node below `/dev` (not a directory).
pub fn dev_node(path: &str) -> bool {
    path.starts_with("/dev/") && matches!(fs::open(path), Some(fs::Node::Dev(_)))
}

/// A raw device: the framebuffer, the input event nodes and the raw A/B partitions.
pub(super) fn raw_device(path: &str) -> bool {
    matches!(path, "/dev/fb0" | "/dev/fb1" | "/dev/fb2" | "/dev/fb3")
        || path.starts_with("/dev/input/event")
        || path.starts_with("/dev/ultar/")
}

/// Whether the caller's right `DEVICE_NODES` covers the node at `path`: a device node below `/dev`
/// whose owner, group and mode decide who opens it, for a holder outside a cell (the nodes are the
/// machine's: a confined view never changes them, whatever rights it kept). Not covered: what the kernel gates itself
/// whatever the mode says (`/dev/ultar/…`: the service nodes, the raw partitions, the installer's
/// disks; any other node with a right of its own) and a terminal's slave (its owner is its user).
pub(super) fn node_admin(path: &str) -> bool {
    let held =
        with(|p| p.g.iso.rights.has(Rights::DEVICE_NODES) && !p.g.iso.confined()).unwrap_or(false);
    held && !path.starts_with("/dev/ultar/")
        && !path.starts_with("/dev/pts/")
        && crate::svcdev::right_for(path).is_none()
        && dev_node(path)
}

/// What `DEVICE_NODES` lets a holder with ids `cred` make of a node: the owner is root before and
/// after (root's ownership opens nothing, see [`dev_gate`]), the group is none of the holder's own,
/// the bits for everybody do not grow and there are no set-id bits. So whatever the holder sets, it
/// gains no way to the device itself: it can only hand a node to a group it is not a member of.
pub(super) fn node_change(old: &Attr, new: &Attr, cred: &Cred) -> bool {
    old.uid == 0
        && new.uid == 0
        && !cred.in_group(new.gid)
        && new.mode & 0o007 & !old.mode == 0
        && new.mode & 0o7000 == 0
}

/// `st_rdev` of a device node (Linux numbers), 0 for anything else.
pub fn rdev(path: &str) -> u64 {
    let Some(d) = path.strip_prefix("/dev/") else {
        return 0;
    };
    if let Some(n) = d.strip_prefix("input/").and_then(crate::input::parse) {
        return crate::input::rdev(n);
    }
    if let Some(r) = crate::svcdev::rdev(d) {
        return r;
    }
    match d {
        "null" => 1 << 8 | 3,
        "zero" => 1 << 8 | 5,
        "random" => 1 << 8 | 8,
        "urandom" => 1 << 8 | 9,
        "tty" => 5 << 8,
        "console" => 5 << 8 | 1,
        "ptmx" => 5 << 8 | 2,
        d if d.starts_with("pts/") => d[4..]
            .parse::<u64>()
            .map(|n| 136 << 8 | (n & 0xff))
            .unwrap_or(0),
        "fb0" => 29 << 8,
        "fb1" => 29 << 8 | 1,
        "fb2" => 29 << 8 | 2,
        "fb3" => 29 << 8 | 3,
        _ => 0,
    }
}

/// May the caller open device node `path` for `want`?
pub(super) fn dev_gate(path: &str, want: u32) -> Result<(), i64> {
    // the service nodes: their own right and nothing else (svcdev)
    if crate::svcdev::right_for(path).is_some() {
        let rights = with(|p| p.g.iso.rights).unwrap_or(Rights::ALL);
        return if crate::svcdev::opens(path, rights) == Some(true) {
            Ok(())
        } else {
            Err(-EACCES)
        };
    }
    // a terminal's slave: it checks its owner itself when it opens (pty.rs), root included
    if path.starts_with("/dev/pts/") {
        return Ok(());
    }
    let (cred, admin, _) = subject();
    let raw = with(|p| p.g.iso.rights.has(Rights::RAW_DEVICE)).unwrap_or(true);
    if admin || raw && raw_device(path) {
        return Ok(());
    }
    let a = of(path).ok_or(-ENOENT)?;
    // the owner root grants nothing by itself: group and other bits decide
    let a = if a.uid == 0 {
        Attr { uid: u32::MAX, ..a }
    } else {
        a
    };
    if allows(&a, &cred, want) {
        Ok(())
    } else {
        Err(-EACCES)
    }
}
