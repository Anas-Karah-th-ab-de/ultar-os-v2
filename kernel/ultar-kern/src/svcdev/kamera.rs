//! `/dev/ultar/kamera`: the pictures of the first USB camera for the call service
//! (drivers/gen_xhci/uvc.rs; while the kernel has none, the camera behind a USB driver process,
//! `svcdev/pci/kamera.rs`): one picture per read – a JPEG (MJPEG frame, maybe without Huffman tables), or from a camera
//! without MJPEG an uncompressed one behind a head of 16 octets (`ultar_uvc::raw`).
//!
//! * open: right `CAMERA` only; one descriptor at a time (`EBUSY`); no camera: `ENODEV`; the
//!   camera refuses the stream: `EIO`. Opening starts the stream, the last close stops it;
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

/// Name below `/dev/`.
pub const NODE: &str = "ultar/kamera";
/// The same camera with the full picture (up to 1280×720) for photos and scans; the two nodes
/// share the one opener.
pub const FULL_NODE: &str = "ultar/kamera-voll";

/// The open node: the camera's serial number, and whether it is the camera behind a driver
/// process.
pub struct KameraFd(pub u64, pub bool);

impl Drop for KameraFd {
    fn drop(&mut self) {
        if self.1 {
            bridge::close(self.0);
        } else {
            uvc::close(self.0);
        }
    }
}

/// Whether the node exists (a camera is there).
pub fn present() -> bool {
    uvc::present() || bridge::present()
}

/// Opens the node (the caller holds the right); `full`: the node of the full picture.
pub fn open(full: bool) -> Result<FdKind, i64> {
    if !uvc::present() && bridge::present() {
        return match bridge::open(full) {
            Ok(id) => Ok(FdKind::Kamera(Arc::new(KameraFd(id, true)))),
            Err(bridge::Refused::Gone) => Err(-ENODEV),
            Err(bridge::Refused::Busy) => Err(-EBUSY),
        };
    }
    match uvc::open(full) {
        Ok(id) => Ok(FdKind::Kamera(Arc::new(KameraFd(id, false)))),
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
