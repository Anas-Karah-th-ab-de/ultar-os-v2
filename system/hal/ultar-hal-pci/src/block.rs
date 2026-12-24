//! The block bridge of a device handle (kernel: `svcdev/pci/block.rs`): the driver process of a
//! disk controller announces a disk, fetches the requests of the kernel's block layer and reports
//! their end. The kernel waits for each answer in place, on paths that hold locks – between
//! [`Device::blk_next`] and [`Device::blk_done`] the driver uses its device handle and its own
//! memory only (no files, no output): the waiting processor runs the driver itself and puts off
//! anything else it asks for.

use crate::Device;
use std::io;

const UPCI_BLK_ATTACH: u64 = 0x5550_4310;
const UPCI_BLK_NEXT: u64 = 0x5550_4311;
const UPCI_BLK_DONE: u64 = 0x5550_4312;
const UPCI_BLK_DETACH: u64 = 0x5550_432c;

/// Bit of [`Device::wait`]'s mask: a request waits to be fetched with [`Device::blk_next`].
pub const BLK_PENDING: u64 = 1 << 61;
/// Largest request the bridge carries (bytes).
pub const BLK_MAX: usize = 128 * 1024;
/// Sector size of the bridge.
const SECTOR: u64 = 512;

/// One request of the kernel's block layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockRequest {
    /// Names the request in [`Device::blk_done`].
    pub id: u64,
    /// 0 read, 1 write, 2 flush.
    pub op: u64,
    /// First sector.
    pub lba: u64,
    /// Sectors to read or write (0 for a flush).
    pub sectors: u64,
}

impl Device {
    /// Announces a disk of `sectors` sectors of 512 bytes; its number in the kernel's block layer.
    pub fn blk_attach(&self, sectors: u64) -> io::Result<u64> {
        let a = [sectors, SECTOR];
        self.ioctl(UPCI_BLK_ATTACH, a.as_ptr() as u64)
    }

    /// The request that waits; a write's data is in `buf`. `None` while none waits.
    pub fn blk_next(&self, buf: &mut [u8]) -> io::Result<Option<BlockRequest>> {
        let mut rec = [0u64, 0, 0, 0, buf.as_mut_ptr() as u64, buf.len() as u64];
        match self.ioctl(UPCI_BLK_NEXT, rec.as_mut_ptr() as u64) {
            Ok(_) => Ok(Some(BlockRequest {
                id: rec[0],
                op: rec[1],
                lba: rec[2],
                sectors: rec[3],
            })),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The medium was pulled: its disk is gone, the next [`Device::blk_attach`] announces a new one.
    pub fn blk_detach(&self) -> io::Result<()> {
        self.ioctl(UPCI_BLK_DETACH, 0).map(|_| ())
    }

    /// Reports the end of request `id`; `data` is what a read returned (at least its length).
    pub fn blk_done(&self, id: u64, ok: bool, data: &[u8]) -> io::Result<()> {
        let rec = [id, !ok as u64, data.as_ptr() as u64];
        self.ioctl(UPCI_BLK_DONE, rec.as_ptr() as u64).map(|_| ())
    }
}
