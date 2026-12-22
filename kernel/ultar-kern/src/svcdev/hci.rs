//! `/dev/ultar/hciN`: the raw HCI transport of a USB Bluetooth controller for the Bluetooth
//! service (the transport itself is `drivers/gen_xhci/bt.rs`).
//!
//! * open: right `BLUETOOTH` only; one descriptor per controller at a time (`EBUSY`), shared by
//!   `dup`/`fork` like any descriptor; the last close frees the controller for the next opener;
//! * `write`: exactly one H4 record per call – `0x01` + an HCI command (3 + length octets) or
//!   `0x02` + ACL data (4 + length octets, at most 1021 data octets); anything else `EINVAL`, a
//!   controller that does not take it `EIO`; vendor commands (OGF `0x3F`: firmware patch RAM,
//!   reset to the boot loader, …) `EPERM` – the Bluetooth service needs none, and a compromised
//!   service must not reprogram or brick the controller (review S-11);
//! * `read`: exactly one record per call – `0x04` + an event or `0x02` + ACL data; a buffer
//!   smaller than the record: `EINVAL` (the record stays); nothing there: waits, or `EAGAIN` with
//!   `O_NONBLOCK`; `poll` reports `POLLIN`;
//! * the controller left: `read`/`write` answer `ENODEV`.
//!
//! A controller behind a USB driver process (`svcdev/pci/hci.rs`) has a node of the same kind:
//! the same checks here, the records go through the bridge instead of the kernel's driver, and a
//! write only queues the record (`EAGAIN` while the queue is full, `EIO` while no process drives
//! the controller).

use super::pci::hci as bridge;
use super::{EAGAIN, EBUSY, EFAULT, EINVAL, EIO, ENODEV};
use crate::drivers::gen_xhci::bt::{self, BtError};
use crate::proc::{self, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// Longest record accepted by `write`: type, ACL header, data.
const MAX_WRITE: usize = 1 + 4 + bt::MAX_ACL_DATA;
/// H4 type of an HCI command.
const H4_COMMAND: u8 = 0x01;
/// Opcode group of the vendor commands.
const OGF_VENDOR: u16 = 0x3f;
const EPERM: i64 = 1;

/// Whether the H4 record is a vendor command.
fn is_vendor_command(rec: &[u8]) -> bool {
    rec.len() >= 3 && rec[0] == H4_COMMAND && u16::from_le_bytes([rec[1], rec[2]]) >> 10 == OGF_VENDOR
}

/// An open controller node.
pub struct HciFd {
    id: u64,
    /// The controller is behind a driver process (`id` is the bridge's serial number).
    bridged: bool,
}

impl HciFd {
    /// The controller is behind a driver process: its bridge wakes readers itself (no polling).
    pub fn bridged(&self) -> bool {
        self.bridged
    }
}

impl Drop for HciFd {
    fn drop(&mut self) {
        if self.bridged {
            bridge::close(self.id);
        } else {
            bt::close(self.id);
        }
    }
}

/// What a read or write on the node needs from the system call.
pub enum Io {
    /// Done: the result.
    Val(i64),
    /// Wait a little (the driver polls) and repeat the call.
    Block,
}

fn errno(e: BtError) -> i64 {
    match e {
        BtError::Gone => -ENODEV,
        BtError::Busy => -EBUSY,
        BtError::Invalid => -EINVAL,
        BtError::Io => -EIO,
    }
}

/// Open controller node `index` (the caller holds the right).
pub fn open(index: u8) -> Result<FdKind, i64> {
    if let Some(r) = bridge::open(index) {
        return Ok(FdKind::Hci(Arc::new(HciFd { id: r?, bridged: true })));
    }
    let id = bt::open(index).map_err(errno)?;
    Ok(FdKind::Hci(Arc::new(HciFd { id, bridged: false })))
}

/// The next record of the node; `Err`: the controller left.
fn take(h: &HciFd) -> Result<Option<Vec<u8>>, i64> {
    if h.bridged {
        return bridge::take(h.id).map_err(|()| -ENODEV);
    }
    bt::recover();
    bt::poll();
    bt::take(h.id).map_err(errno)
}

fn untake(h: &HciFd, rec: Vec<u8>) {
    if h.bridged {
        bridge::untake(h.id, rec);
    } else {
        bt::untake(h.id, rec);
    }
}

/// The node behind descriptor `fd` and whether it is non-blocking.
fn handle(fd: u64) -> Option<(Arc<HciFd>, bool)> {
    with(|p| match p.fd(fd) {
        Some(d) => match &d.kind {
            FdKind::Hci(h) => Some((h.clone(), d.flags & 0x800 != 0)),
            _ => None,
        },
        None => None,
    })
    .flatten()
}

/// `read` on a node; `None` if `fd` is not one.
pub fn sys_read(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (h, nonblock) = handle(fd)?;
    let rec = match take(&h) {
        Ok(Some(r)) => r,
        Ok(None) if nonblock => return Some(Io::Val(-EAGAIN)),
        Ok(None) => return Some(Io::Block),
        Err(e) => return Some(Io::Val(e)),
    };
    if rec.len() as u64 > n {
        untake(&h, rec);
        return Some(Io::Val(-EINVAL));
    }
    if !with(|p| proc::write_user(p.space(), buf, &rec)).unwrap_or(false) {
        untake(&h, rec);
        return Some(Io::Val(-EFAULT));
    }
    Some(Io::Val(rec.len() as i64))
}

/// `write` on a node; `None` if `fd` is not one.
pub fn sys_write(fd: u64, buf: u64, n: u64) -> Option<i64> {
    let (h, _) = handle(fd)?;
    if n == 0 || n as usize > MAX_WRITE {
        return Some(-EINVAL);
    }
    let Some(rec) = with(|p| proc::read_user(p.space(), buf, n as usize)).flatten() else { return Some(-EFAULT) };
    if is_vendor_command(&rec) {
        return Some(-EPERM);
    }
    if h.bridged {
        if !bt::valid(&rec) {
            return Some(-EINVAL);
        }
        return Some(bridge::send(h.id, rec).map_or_else(|e| e, |()| n as i64));
    }
    Some(match bt::send(h.id, &rec) {
        Ok(()) => n as i64,
        Err(e) => errno(e),
    })
}

/// Whether a read on the node would not wait (`poll`).
pub fn ready(h: &HciFd) -> bool {
    if h.bridged {
        return bridge::ready(h.id);
    }
    bt::poll();
    bt::ready(h.id)
}
