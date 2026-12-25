//! Files without extents (OFFEN-PLAN 3.9): ext2 and ext3 make no others, and an ext4 may still have some
//! from there. The inode holds 12 block numbers, then the number of a block full of numbers, of one two
//! levels deep and of one three levels deep. A number 0 is a hole.

use crate::sparse::located;
use crate::{Extent, Runs};
use alloc::vec;
use alloc::vec::Vec;

/// Block numbers in the inode itself.
const DIRECT: u64 = 12;
/// Most blocks of numbers one file is walked for: 512 GiB with 4-KiB blocks, the largest file there is with
/// 1-KiB blocks.
pub const NUMBER_BLOCKS_MAX: u32 = 1 << 17;
/// Most pieces of one file (32 MiB in memory): four times those of the largest file of ext3, which has
/// a block of numbers after every 1024 of its own.
const PIECES_MAX: usize = 1 << 20;

/// The most blocks a file can have with blocks of `bs` bytes.
pub fn capacity(bs: u64) -> u64 {
    let per = bs / 4;
    DIRECT + per + per * per + per * per * per
}

fn number(block: &[u8], k: usize) -> u64 {
    block.get(k * 4..k * 4 + 4).map_or(0, |b| u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
}

struct Reader<'a> {
    per: u64,
    /// The next block of the file, and the first one that is not asked for.
    at: u64,
    end: u64,
    /// Blocks it may still name: no file has more than its file system, a broken map may name the same
    /// one again and again.
    left: u64,
    data: Vec<Extent>,
    tree: Runs,
    read: &'a mut dyn FnMut(u64) -> Option<Vec<u8>>,
}

impl Reader<'_> {
    /// The part of the file below `number`, `level` blocks of numbers deep.
    fn walk(&mut self, number_at: u64, level: u32) -> Option<()> {
        if self.at >= self.end {
            return Some(());
        }
        if number_at == 0 {
            self.at += self.per.pow(level);
            return Some(());
        }
        self.left = self.left.checked_sub(1)?;
        if level == 0 {
            let (file_block, disk_block) = (self.at, number_at);
            self.at += 1;
            if let Some(e) = self.data.last_mut() {
                if (e.file_block + e.blocks, e.disk_block + e.blocks) == (file_block, disk_block) {
                    e.blocks += 1;
                    return Some(());
                }
            }
            if self.data.len() >= PIECES_MAX || self.data.try_reserve(1).is_err() {
                return None;
            }
            self.data.push(Extent { file_block, disk_block, blocks: 1, uninit: false });
            return Some(());
        }
        if self.tree.len() >= NUMBER_BLOCKS_MAX as usize || self.tree.try_reserve(1).is_err() {
            return None;
        }
        self.tree.push((number_at, 1));
        let block = (self.read)(number_at)?;
        for k in 0..self.per as usize {
            self.walk(number(&block, k), level - 1)?;
        }
        Some(())
    }
}

/// What the map `root` (the 60 bytes in the inode) names of the first `blocks` blocks of the file, in order,
/// and the blocks of numbers it takes. `read` gives a block of the disk, `most` is how many the file system
/// has. `None`: one of them could not be read, memory was refused, or the map is broken.
pub fn read(
    root: &[u8],
    bs: u64,
    (blocks, most): (u64, u64),
    read: &mut dyn FnMut(u64) -> Option<Vec<u8>>,
) -> Option<(Vec<Extent>, Runs)> {
    if bs < 1024 {
        return None;
    }
    let mut r = Reader {
        per: bs / 4,
        at: 0,
        end: blocks.min(capacity(bs)),
        left: most,
        data: Vec::new(),
        tree: Runs::new(),
        read,
    };
    for k in 0..DIRECT as usize {
        r.walk(number(root, k), 0)?;
    }
    for level in 1..=3u32 {
        r.walk(number(root, DIRECT as usize + level as usize - 1), level)?;
    }
    Some((r.data, r.tree))
}

/// A map that is written anew.
pub struct Map {
    /// The runs that have blocks: first block in the file, on the disk, how many.
    runs: Vec<(u64, u64, u64)>,
    per: u64,
}

impl Map {
    /// The map over `runs`, the blocks of a file in order (holes start at [`crate::HOLE`]). `None`: the file
    /// is larger than a map can name, or one of its blocks lies beyond what 32 bits reach.
    pub fn new(runs: &[(u64, u64)], bs: u64) -> Option<Map> {
        let total: u64 = runs.iter().map(|r| r.1).sum();
        let runs = located(runs);
        let reached = runs.iter().all(|r| r.1.checked_add(r.2).is_some_and(|end| end <= 1 << 32));
        (bs >= 1024 && total <= capacity(bs) && reached).then_some(Map { runs, per: bs / 4 })
    }

    /// The runs that touch the `len` file blocks from `first` on.
    fn within(&self, first: u64, len: u64) -> &[(u64, u64, u64)] {
        let from = self.runs.partition_point(|r| r.0 + r.2 <= first);
        let to = self.runs.partition_point(|r| r.0 < first + len);
        &self.runs[from..to.max(from)]
    }

    /// Where the parts below the inode's last three numbers begin: first file block and level.
    fn parts(&self) -> [(u64, u32); 3] {
        let (one, two) = (self.per, self.per * self.per);
        [(DIRECT, 1), (DIRECT + one, 2), (DIRECT + one + two, 3)]
    }

    fn count(&self, first: u64, level: u32) -> u64 {
        let span = self.per.pow(level);
        if self.within(first, span).is_empty() {
            return 0;
        }
        let below = span / self.per;
        1 + if level > 1 { (0..self.per).map(|k| self.count(first + k * below, level - 1)).sum() } else { 0 }
    }

    /// How many blocks of numbers it takes: none for a part of the file that is a hole.
    pub fn blocks(&self) -> u64 {
        self.parts().iter().map(|p| self.count(p.0, p.1)).sum()
    }

    /// The block numbers of the file blocks from `first` on into `out`.
    fn numbers(&self, first: u64, out: &mut [u8]) {
        let len = out.len() as u64 / 4;
        for &(file, disk, n) in self.within(first, len) {
            for b in file.max(first)..(file + n).min(first + len) {
                let at = (b - first) as usize * 4;
                out[at..at + 4].copy_from_slice(&((disk + (b - file)) as u32).to_le_bytes());
            }
        }
    }

    fn node(
        &self,
        (first, level): (u64, u32),
        next: &mut dyn FnMut() -> Option<u64>,
        put: &mut dyn FnMut(u64, &[u8]) -> Option<()>,
    ) -> Option<u64> {
        let span = self.per.pow(level);
        if self.within(first, span).is_empty() {
            return Some(0);
        }
        let place = next()?;
        let mut block = vec![0u8; self.per as usize * 4];
        if level == 1 {
            self.numbers(first, &mut block);
        } else {
            let below = span / self.per;
            for (k, slot) in (0..).zip(block.chunks_exact_mut(4)) {
                let child = self.node((first + k * below, level - 1), next, put)?;
                slot.copy_from_slice(&(child as u32).to_le_bytes());
            }
        }
        put(place, &block)?;
        Some(place)
    }

    /// Writes its blocks of numbers with `put`, in the places `next` gives ([`Map::blocks`] of them); the 60
    /// bytes for the inode. `None`: no place, or a block could not be written.
    pub fn write(
        &self,
        next: &mut dyn FnMut() -> Option<u64>,
        put: &mut dyn FnMut(u64, &[u8]) -> Option<()>,
    ) -> Option<[u8; 60]> {
        let mut root = [0u8; 60];
        self.numbers(0, &mut root[..DIRECT as usize * 4]);
        for (k, part) in (DIRECT as usize..).zip(self.parts()) {
            let place = self.node(part, next, put)?;
            root[k * 4..k * 4 + 4].copy_from_slice(&(place as u32).to_le_bytes());
        }
        Some(root)
    }
}
