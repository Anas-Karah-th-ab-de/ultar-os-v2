//! UNMAP: a stick is told which of its blocks hold nothing any more (SBC-3 5.35), so that it can clear them, the
//! spare ones too, which nobody can write over (OFFEN-PLAN 9.9d). Whether it knows the command is asked when somebody
//! wants it (`BlockDev::discards`), never when it is put in: most sticks do not know it, and one that hangs on the
//! question hangs while it is being formatted instead of at every start.

use super::disk::UsbDisk;
use crate::driver::Result;

pub(super) const INQUIRY: u8 = 0x12;
pub(super) const UNMAP: u8 = 0x42;
/// Bytes asked of a page of the device's data (SPC-4 7.8).
const PAGE: usize = 64;
/// Most bytes one command names, whatever the stick says: the list of the disks is locked meanwhile.
const MOST: u64 = 64 << 20;

fn be32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Blocks one UNMAP may name: page B2 says whether the device knows the command (LBPU), page B0 how many blocks and
/// how many ranges it takes. A page that is not the one asked for (a stick that answers every INQUIRY alike) counts
/// as "no".
fn limit(blocks: &[u8], provisioning: &[u8]) -> u64 {
    let page = |b: &[u8], code: u8| b.len() > 5 && b[1] == code;
    if !page(blocks, 0xb0) || !page(provisioning, 0xb2) || provisioning[5] & 0x80 == 0 || be32(blocks, 24) == 0 {
        return 0;
    }
    be32(blocks, 20) as u64
}

impl UsbDisk {
    /// A page of the device's data; `None`: it has none of this number.
    fn page(&mut self, code: u8) -> Option<[u8; PAGE]> {
        self.ask(&[INQUIRY, 1, code, 0, PAGE as u8, 0]).ok()
    }

    /// Sectors of 512 bytes one [`unmap_blocks`](Self::unmap_blocks) may name; 0: the device does not know the command.
    pub(super) fn unmap_most(&mut self) -> u64 {
        let blocks = match self.unmap {
            Some(n) => n,
            None => {
                let limits = self.page(0xb0);
                let n = limits.zip(limits.and_then(|_| self.page(0xb2))).map_or(0, |(b0, b2)| limit(&b0, &b2));
                let n = n.min(MOST / 512 / self.per_block());
                self.unmap = Some(n);
                n
            }
        };
        blocks * self.per_block()
    }

    /// Lets go of the sectors `lba..lba + count` (whole blocks among them).
    pub(super) fn unmap_blocks(&mut self, lba: u64, count: u64) -> Result<()> {
        let per = self.per_block();
        let (first, end) = (lba.div_ceil(per), (lba + count) / per);
        if count > self.unmap_most() {
            return Err("UNMAP: zu viele Bloecke auf einmal".into());
        }
        if end <= first {
            return Ok(());
        }
        // one range: length of what follows, length of the ranges, first block, number of blocks
        let mut list = [0u8; 24];
        list[..2].copy_from_slice(&22u16.to_be_bytes());
        list[2..4].copy_from_slice(&16u16.to_be_bytes());
        list[8..16].copy_from_slice(&first.to_be_bytes());
        list[16..20].copy_from_slice(&((end - first) as u32).to_be_bytes());
        self.forget(lba, lba + count);
        self.send(&[UNMAP, 0, 0, 0, 0, 0, 0, 0, list.len() as u8, 0], &list)
    }
}
