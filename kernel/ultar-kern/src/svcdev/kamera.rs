//! `/dev/ultar/kamera`: the pictures of the first USB camera for the camera service
//! (drivers/gen_xhci/uvc.rs; after the kernel's own cameras the one behind a USB driver process,
//! `svcdev/pci/kamera.rs`): one picture per read – a JPEG (MJPEG frame, maybe without Huffman tables), or from a camera
//! without MJPEG an uncompressed one behind a head of 16 octets (`ultar_uvc::raw`).
//!
//! * `kamera2` … `kamera4` (each with its `-voll`): the further cameras in the order they were
//!   plugged in. The nodes have no gap: when a camera leaves, those behind it move up; an open
//!   descriptor stays with its camera;
//! * open: right `CAMERA` only; one descriptor of a camera at a time (`EBUSY`); no camera:
//!   `ENODEV`; the camera refuses the stream: `EIO`. Opening starts the stream, the last close
//!   stops it;
//! * `read`: the newest picture not read yet, whole (a buffer smaller than the picture: `ENOSPC`,
//!   the picture is dropped); none yet: waits, or `EAGAIN` with `O_NONBLOCK`; the camera left:
//!   `ENODEV`;
//! * `poll`: `POLLIN` when a new picture waits; `write` is not offered.

use super::{EAGAIN, EBUSY, EFAULT, EINVAL, EIO, ENODEV, ENOSPC};
use super::pci::kamera as bridge;
use crate::drivers::gen_xhci::uvc::{self, CamError};
use crate::proc::{self, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;

/// Names below `/dev/` of each camera: the small picture of a call, and the full one (up to
/// 1280×720) for photos and scans; the two nodes of a camera share its one opener.
const NODES: [[&str; 2]; 4] = [
    ["ultar/kamera", "ultar/kamera-voll"],
    ["ultar/kamera2", "ultar/kamera2-voll"],
    ["ultar/kamera3", "ultar/kamera3-voll"],
    ["ultar/kamera4", "ultar/kamera4-voll"],
];

/// The open node: the camera's serial number, whether it is the camera behind a driver process,
/// and the name it was opened by (`fstat`).
pub struct KameraFd(pub u64, pub bool, pub &'static str);

impl Drop for KameraFd {
    fn drop(&mut self) {
        if self.1 {
            bridge::close(self.0);
        } else {
            uvc::close(self.0);
        }
    }
}

/// How many cameras have their nodes now: the kernel's own, then the one behind a driver process.
fn count() -> usize {
    (uvc::count() + usize::from(bridge::present())).min(NODES.len())
}

/// The camera and the picture (`true`: the full one) of node `d`, whether it is there or not.
pub fn index(d: &str) -> Option<(usize, bool)> {
    let of = |(i, n): (usize, &[&str; 2])| n.iter().position(|n| *n == d).map(|full| (i, full == 1));
    NODES.iter().enumerate().find_map(of)
}

/// Node `d` if its camera is there.
pub fn node(d: &str) -> Option<&'static str> {
    let (which, full) = index(d)?;
    (which < count()).then_some(NODES[which][usize::from(full)])
}

/// The names below `/dev/` of the nodes that are there.
pub fn names() -> impl Iterator<Item = &'static str> {
    NODES.iter().take(count()).flatten().copied()
}

/// Opens a node of camera `which` (the caller holds the right); `full`: the full picture.
pub fn open(which: usize, full: bool) -> Result<FdKind, i64> {
    let own = uvc::count();
    let name = NODES[which][usize::from(full)];
    if which == own && bridge::present() {
        return match bridge::open(full) {
            Ok(id) => Ok(FdKind::Kamera(Arc::new(KameraFd(id, true, name)))),
            Err(bridge::Refused::Gone) => Err(-ENODEV),
            Err(bridge::Refused::Busy) => Err(-EBUSY),
        };
    }
    match uvc::open(which, full) {
        Ok(id) => Ok(FdKind::Kamera(Arc::new(KameraFd(id, false, name)))),
        Err(CamError::Gone) => Err(-ENODEV),
        Err(CamError::Busy) => Err(-EBUSY),
        Err(CamError::Io) => Err(-EIO),
    }
}

/// What a read needs from the system call.
pub enum Io {
    /// Done: the result.
    Val(i64),
    /// Wait a little and repeat the call.
    Block,
}

fn handle(fd: u64) -> Option<(u64, bool, bool)> {
    with(|p| match p.fd(fd) {
        Some(d) => match &d.kind {
            FdKind::Kamera(k) => Some((k.0, k.1, d.flags & 0x800 != 0)),
            _ => None,
        },
        None => None,
    })
    .flatten()
}

/// `read` on the node; `None` if `fd` is not it.
pub fn sys_read(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (id, bridged, nonblock) = handle(fd)?;
    if n == 0 {
        return Some(Io::Val(-EINVAL));
    }
    let taken = if bridged {
        bridge::take(id).map_err(|_| ())
    } else {
        uvc::poll();
        uvc::take(id).map_err(|_| ())
    };
    let pic = match taken {
        Ok(Some(p)) => p,
        Ok(None) => return Some(if nonblock { Io::Val(-EAGAIN) } else { Io::Block }),
        Err(()) => return Some(Io::Val(-ENODEV)),
    };
    if pic.len() as u64 > n {
        return Some(Io::Val(-ENOSPC));
    }
    if !with(|p| proc::write_user(p.space(), buf, &pic)).unwrap_or(false) {
        return Some(Io::Val(-EFAULT));
    }
    Some(Io::Val(pic.len() as i64))
}

/// `poll` bit: a new picture is there.
pub fn ready(k: &KameraFd) -> bool {
    if k.1 {
        return bridge::ready(k.0);
    }
    uvc::poll();
    uvc::ready(k.0)
}
