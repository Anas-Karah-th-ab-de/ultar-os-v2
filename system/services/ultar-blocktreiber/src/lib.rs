//! # ultar-blocktreiber – a disk driven by a process
//!
//! virtio-blk (virtio 1.2 §5.2, PCI `1af4:1042`, or `1af4:1001` with its modern interface) and NVMe
//! (module [`nvme`], option `--nvme`) a SATA disk of an AHCI controller (module [`ahci`], option
//! `--ahci`) the card of an SD host controller (module [`sdhci`], option `--sdhci`) and the first ATA drive of
//! an IDE controller (module [`ide`], option `--ide`) driven
//! through the Ultar kernel's device handle (`ultar-hal-pci`, ADR `adr-treiber-benutzermodus`,
//! docs/archiv/integration/block-bruecke.md). The block layer and the file systems stay in the kernel;
//! their requests cross the block bridge of the handle one at a time. The disk's DMA reaches only
//! the buffers of this process (own IOMMU domain): a device that answers wrongly breaks a process
//! without rights, the kernel fails the request and the disk waits for the next driver.
//!
//! What this module holds is plain arithmetic and decoding, host-tested; `main.rs` does the I/O.

pub mod ahci;
pub mod ide;
pub mod nvme;
pub mod sdhci;

use ultar_hal_pci::{BlockRequest, BLK_MAX};

/// The device takes `VIRTIO_BLK_T_FLUSH` (§5.2.3).
pub const F_FLUSH: u64 = 1 << 9;
/// The device is read-only.
pub const F_RO: u64 = 1 << 5;
/// Bytes of the request header: type, reserved, sector.
pub const HDR: usize = 16;
/// Bytes of a sector on the bridge and in virtio-blk's addressing.
pub const SECTOR: usize = 512;
/// The driver's DMA memory: a page whose end holds the header, then the data, then the status.
pub const PAGE: usize = 4096;
/// Pages of that memory.
pub const PAGES: usize = 1 + BLK_MAX / PAGE + 1;
/// Where the data starts in it; the header ends here.
pub const DATA: usize = PAGE;

const T_IN: u32 = 0;
const T_OUT: u32 = 1;
const T_FLUSH: u32 = 4;

/// What one request of the bridge asks of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    #[allow(missing_docs)]
    Read,
    #[allow(missing_docs)]
    Write,
    #[allow(missing_docs)]
    Flush,
}

/// A request of the bridge, checked against the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    #[allow(missing_docs)]
    pub op: Op,
    #[allow(missing_docs)]
    pub lba: u64,
    /// Bytes of data.
    pub len: usize,
}

/// Checks a request of the kernel against the disk of `capacity` sectors: a known operation, at
/// most [`BLK_MAX`] bytes, inside the disk. `None`: the request is refused.
pub fn job(r: &BlockRequest, capacity: u64) -> Option<Job> {
    let op = match r.op {
        0 => Op::Read,
        1 => Op::Write,
        2 => Op::Flush,
        _ => return None,
    };
    if op == Op::Flush {
        return Some(Job { op, lba: 0, len: 0 });
    }
    let end = r.lba.checked_add(r.sectors)?;
    if r.sectors == 0 || r.sectors > (BLK_MAX / SECTOR) as u64 || end > capacity {
        return None;
    }
    Some(Job {
        op,
        lba: r.lba,
        len: r.sectors as usize * SECTOR,
    })
}

/// The request header of virtio-blk for `job`.
pub fn header(job: &Job) -> [u8; HDR] {
    let t = match job.op {
        Op::Read => T_IN,
        Op::Write => T_OUT,
        Op::Flush => T_FLUSH,
    };
    let mut h = [0u8; HDR];
    h[..4].copy_from_slice(&t.to_le_bytes());
    h[8..].copy_from_slice(&job.lba.to_le_bytes());
    h
}

/// One part of the descriptor chain: offset in the DMA memory, length, written by the device.
pub type Part = (usize, u32, bool);

/// The two parts of the chain for `job` (virtio 1.x leaves the framing to the driver, §2.7.4):
/// what the device reads (header, a write's data), then what it writes (a read's data, status).
pub fn chain(job: &Job) -> [Part; 2] {
    let (hdr, len) = (DATA - HDR, job.len);
    match job.op {
        Op::Read => [(hdr, HDR as u32, false), (DATA, len as u32 + 1, true)],
        Op::Write => [(hdr, (HDR + len) as u32, false), (DATA + len, 1, true)],
        Op::Flush => [(hdr, HDR as u32, false), (DATA, 1, true)],
    }
}

/// Where the device writes the status byte of `job`.
pub fn status_at(job: &Job) -> usize {
    DATA + if job.op == Op::Flush { 0 } else { job.len }
}

/// Whether the device finished `job`: it reports exactly the bytes it had to write and the
/// status `VIRTIO_BLK_S_OK`.
pub fn finished(job: &Job, used_len: u32, status: u8) -> bool {
    let written = if job.op == Op::Read { job.len + 1 } else { 1 };
    status == 0 && used_len as usize == written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(op: u64, lba: u64, sectors: u64) -> BlockRequest {
        BlockRequest {
            id: 1,
            op,
            lba,
            sectors,
        }
    }

    #[test]
    fn requests_are_checked_against_the_disk() {
        assert_eq!(
            job(&req(0, 8, 8), 16),
            Some(Job {
                op: Op::Read,
                lba: 8,
                len: 4096
            })
        );
        assert_eq!(job(&req(0, 9, 8), 16), None);
        assert_eq!(job(&req(1, u64::MAX, 2), u64::MAX), None);
        assert_eq!(job(&req(1, 0, 0), 16), None);
        assert_eq!(job(&req(1, 0, 257), 1 << 20), None);
        assert_eq!(job(&req(1, 0, 256), 1 << 20).map(|j| j.len), Some(BLK_MAX));
        assert_eq!(job(&req(3, 0, 1), 16), None);
        assert_eq!(job(&req(2, 99, 99), 16).map(|j| j.op), Some(Op::Flush));
    }

    #[test]
    fn header_names_type_and_sector() {
        let j = job(&req(1, 0x0102_0304_0506, 1), u64::MAX).unwrap();
        let h = header(&j);
        assert_eq!(&h[..8], &[1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&h[8..], &[6, 5, 4, 3, 2, 1, 0, 0]);
        assert_eq!(header(&job(&req(2, 0, 0), 1).unwrap())[0], 4);
    }

    #[test]
    fn chain_stays_inside_the_memory_and_ends_with_the_status() {
        for (op, sectors) in [(0, 1), (0, 256), (1, 1), (1, 256), (2, 0)] {
            let j = job(&req(op, 0, sectors), 1 << 20).unwrap();
            let [a, b] = chain(&j);
            assert!(!a.2 && b.2);
            assert_eq!(
                a.0 + a.1 as usize,
                if op == 1 { DATA + j.len } else { DATA }
            );
            assert_eq!(b.0 + b.1 as usize, status_at(&j) + 1);
            assert!(b.0 + b.1 as usize <= PAGES * PAGE);
        }
    }

    #[test]
    fn only_a_complete_answer_counts() {
        let r = job(&req(0, 0, 8), 16).unwrap();
        assert!(finished(&r, 4097, 0));
        assert!(!finished(&r, 4096, 0));
        assert!(!finished(&r, 4097, 1));
        let w = job(&req(1, 0, 8), 16).unwrap();
        assert!(finished(&w, 1, 0));
        assert!(!finished(&w, 0, 0));
        assert!(!finished(&w, 1, 2));
    }
}
