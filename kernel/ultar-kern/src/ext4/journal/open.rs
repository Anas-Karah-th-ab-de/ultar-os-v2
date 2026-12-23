//! Taking the journal into use at the mount: what it holds goes to its places first.

use super::{le32, wr, Ext4, Log, Txn, WResult, JOURNAL_MAX, PIECE, READ_FAILED, RECOVER, WRITE_FAILED};
use crate::ext4::crc32c;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use ultar_ext4::journal::{replay, Super, SUPER_BYTES};

impl Ext4 {
    /// Makes the file system writable: what its journal holds goes to its places, then its journal
    /// is used for every change. `false`: it must not be written (an unknown layout, a journal that
    /// cannot be replayed). A file system without a journal is written as it always was.
    pub fn open_rw(&self) -> bool {
        match self.load_journal() {
            Ok(log) => {
                *self.log.lock() = log;
                self.writable()
            }
            Err(e) => {
                crate::kprintln!("[ext4] {}", crate::msg::ext4_journal_refused(self.disk, e));
                false
            }
        }
    }

    fn load_journal(&self) -> WResult<Option<Log>> {
        let sb = self.sb().ok_or(READ_FAILED)?;
        let recover = le32(&sb, 96) & RECOVER != 0;
        let none = |why| if recover { Err(why) } else { Ok(None) };
        // no journal, or one on another device
        if le32(&sb, 92) & 4 == 0 || le32(&sb, 0xE0) == 0 {
            return none("journal missing");
        }
        // checksums of a kind this writer does not know: nothing is written at all
        if le32(&sb, 100) & 0x10 != 0 && !self.csum(&sb) {
            return none("group checksums");
        }
        let Some(runs) = self.journal_runs(le32(&sb, 0xE0)) else { return none("journal inode") };
        let blocks: u64 = runs.iter().map(|r| r.1).sum();
        if blocks > JOURNAL_MAX {
            return none("journal size");
        }
        let raw = self.read_blocks(runs[0].0, 1).ok_or(READ_FAILED)?;
        let Some(mut sup) = Super::parse(&raw, self.bs, blocks).filter(|s| s.checksum_ok(&raw, crc32c)) else { return none("journal superblock") };
        let mut raw = raw;
        raw.truncate(SUPER_BYTES);
        if recover {
            self.replay_journal(&mut sup, &mut raw, &runs)?;
        } else if sup.start != 0 {
            // in use without the mark: not this journal's state any more (as Linux, it is emptied);
            // the numbers go on after the ones that stand in it
            let mut read = |at: u32| self.read_blocks(ultar_ext4::map_blocks(&runs, u64::from(at), 1)?.first()?.0, 1);
            sup.sequence = replay(&sup, crc32c, &mut read, &mut |_, _| Some(())).map_err(|_| "journal damaged")?.0.wrapping_add(1);
            sup.start = 0;
        }
        // smaller than Linux's smallest journal: a change might not fit
        if sup.maxlen - sup.first < 512 {
            return Ok(None);
        }
        sup.incompat = Super::features(self.csum(&sb), self.dsize >= 64);
        let format = sup.format(crc32c);
        let head = sup.first;
        Ok(Some(Log { runs, raw, sup, format, armed: false, broken: false, head, used: 0, waiting: BTreeMap::new(), freed: Vec::new(), freed_waiting: Vec::new(), txn: None, open: Txn::default(), open_ms: 0, last_ms: 0 }))
    }

    /// The disk runs of the journal inode, in order and without holes.
    fn journal_runs(&self, ino: u64) -> Option<Vec<(u64, u64)>> {
        let node = self.inode(ino)?;
        if node.flags & 0x80000 == 0 || node.flags & 0x1000_0000 != 0 || node.mode & 0xF000 != 0x8000 {
            return None;
        }
        let mut found = Vec::new();
        self.extents(&node.block, &mut found);
        let (mut runs, mut next) = (Vec::new(), 0u64);
        for (at, disk, len, _) in found {
            if at != next || self.lba(disk, len).is_none() {
                return None;
            }
            next += len;
            runs.push((disk, len));
        }
        // the inode's size bounds the journal, not blocks past it
        (next > 0 && next * self.bs <= node.size).then_some(runs)
    }

    /// Replays the journal and marks it and the file system clean.
    fn replay_journal(&self, sup: &mut Super, raw: &mut [u8], runs: &[(u64, u64)]) -> WResult<()> {
        let mut read = |at: u32| {
            let place = ultar_ext4::map_blocks(runs, u64::from(at), 1)?;
            self.read_blocks(place.first()?.0, 1)
        };
        // neighbours in one request: each one costs the marks of an encrypted partition a flush of its own
        let mut run = BTreeMap::new();
        let mut write = |b: u64, data: &[u8]| {
            run.insert(b, data.to_vec());
            if run.len() * self.bs as usize >= PIECE {
                self.write_home(&core::mem::take(&mut run)).ok()?;
            }
            Some(())
        };
        let (sequence, written) = replay(sup, crc32c, &mut read, &mut write).map_err(|_| "journal damaged")?;
        self.write_home(&run)?;
        self.gd_cache.lock().clear();
        self.flush_disk()?;
        sup.start = 0;
        sup.sequence = sequence.wrapping_add(1);
        sup.store(raw, crc32c);
        wr(self.disk, self.lba(runs[0].0, 1).ok_or(READ_FAILED)?, raw).ok_or(WRITE_FAILED)?;
        self.flush_disk()?;
        self.mark_recover(false)?;
        self.flush_disk()?;
        crate::kprintln!("[ext4] {}", crate::msg::ext4_journal_replayed(self.disk, written));
        // (a file system that was being resized: what is known of it here is the old layout)
        if Ext4::probe(self.disk, self.part).is_none_or(|now| now.blocks != self.blocks || now.geo != self.geo) {
            return Err("layout changed, usable after the next start");
        }
        Ok(())
    }
}
