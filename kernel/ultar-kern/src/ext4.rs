//! ext4 lesen (eigene Umsetzung nach der offenen Beschreibung des Formats): Superblock, Gruppendeskriptoren
//! (32/64 Bit), Inodes, Extent-Bäume und klassische Blockzeiger, Verzeichnisse (linear, auch HTree),
//! symbolische Verknüpfungen. Damit liest der Ultar-Kern die Ubuntu-Partition `ultar-compat` ohne Linux.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use ultar_ext4::{dirent, htree};

mod spool;
pub use spool::Spool;

pub struct Ext4 {
    pub disk: usize,
    /// This file system's number in the block cache ([`CACHE`], `Key::owner`).
    id: u64,
    pub part: u64,
    bs: u64,
    ipg: u64,
    isize: u64,
    dsize: u64,
    /// Where superblock backups and descriptor blocks lie (`meta_bg`, `sparse_super2`: OFFEN-PLAN 3.14).
    geo: ultar_ext4::Geometry,
    /// Blocks of the file system (superblock `s_blocks_count`): no block at or past it is read or
    /// written ([`Ext4::lba`]), so a block number from the disk cannot reach another partition.
    blocks: u64,
    /// Group descriptor blocks read so far (disk block, content): every inode lookup and every
    /// allocation needs one, so they are read from the disk only once.
    gd_cache: spin::Mutex<Vec<(u64, Vec<u8>)>>,
    /// Blocks a large file being written holds in memory only (`ext4/spool.rs`): written with data,
    /// but marked used on the disk only when the file is finished. A stop before that (restart,
    /// power, the deadline of a laboratory run) leaves them free on the disk instead of taken
    /// without an owner (device report HW-3 I2: 193 GiB lost that way, e2fsck "block bitmap
    /// differences"). Runs `(first block, count)`, adjacent ones merged.
    reserved: spin::Mutex<Vec<(u64, u64)>>,
    /// Where the search for free blocks starts (a block number; its group is the first one looked at): no
    /// group before it has a block to give - all taken on the disk or held in `reserved`. The blocks found
    /// are the same as with a search from group 0, only the walk over the full groups is saved: a file of
    /// 180 GiB read the bitmaps of 1440 full groups before every 32-MiB piece (device report 2026-12-11
    /// I3: 80 MB/s and falling). Blocks given back lower it ([`Ext4::give_back`], [`Ext4::set_runs`]).
    alloc_from: core::sync::atomic::AtomicU64,
}

/// At most this many descriptor blocks stay cached (256 × 4 KiB = 1 MiB, 16384 groups at 64 bytes).
const GD_CACHE_MAX: usize = 256;

/// Most bytes the metadata cache holds (inode table, directory, extent and indirect blocks of all
/// mounted ext4 file systems together).
const CACHE_LIMIT: usize = 4 << 20;
/// A read of more than this many bytes goes past the cache (a huge directory would push out
/// everything else).
const CACHE_RUN_MAX: usize = CACHE_LIMIT / 8;

/// Metadata blocks read from the disks (`OFFEN-PLAN.md` 3.12): resolving a path reads every
/// component's inode and directory from here instead of from the disk.
///
/// It stays equal to the disk: every write of a block device drops the entries it overlaps
/// ([`disk_written`], called by `driver::write_dev` before the write, with the lock of the block
/// devices held), a raw write through a device node drops everything ([`cache_clear`]); and what
/// a reader read from the disk is inserted while that reader still holds the same lock
/// ([`Ext4::meta_blocks`]), so no write can come between its read and its insert. Order of the
/// locks: `driver::BLOCK`, then this one.
static CACHE: spin::Mutex<ultar_ext4::cache::BlockCache> = spin::Mutex::new(ultar_ext4::cache::BlockCache::new(CACHE_LIMIT));
/// Next [`Ext4::id`].
static NEXT_ID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

/// Sectors `lba..` (in the device's sectors of `sector_size` bytes) of block device `disk` are
/// written now, `bytes` long: drops the cached blocks they touch. Call with `driver::BLOCK` held.
pub fn disk_written(disk: usize, lba: u64, bytes: usize, sector_size: usize) {
    let scale = (sector_size as u64 / ultar_ext4::cache::SECTOR).max(1);
    let count = (bytes as u64).div_ceil(ultar_ext4::cache::SECTOR);
    CACHE.lock().written(disk as u64, lba.saturating_mul(scale), count);
}

/// A write of unknown reach (a raw device node, which may lie beneath an encrypted or logical
/// volume): drops the whole metadata cache.
pub fn cache_clear() {
    CACHE.lock().clear();
}

/// Searches for free blocks since the start and the block bitmaps they looked at (all ext4 mounts).
static ALLOC_CALLS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static ALLOC_BITMAPS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// `/proc/ultar/ext4`: the metadata cache's counters since the start, and how many block bitmaps the
/// searches for free blocks looked at (a large file must not look at the full groups before it again).
pub fn cache_text() -> String {
    let s = CACHE.lock().stats();
    let relaxed = core::sync::atomic::Ordering::Relaxed;
    alloc::format!(
        "zwischenspeicher eintraege {} bytes {} grenze {} treffer {} fehlgriffe {} verworfen_schreiben {} verdraengt {}\nzuteilung aufrufe {} bitmaps {}\n",
        s.entries, s.bytes, CACHE_LIMIT, s.hits, s.misses, s.dropped, s.evicted, ALLOC_CALLS.load(relaxed), ALLOC_BITMAPS.load(relaxed)
    )
}

impl Drop for Ext4 {
    fn drop(&mut self) {
        CACHE.lock().drop_owner(self.id);
    }
}

/// Where a file lies on the disk.
pub struct Layout {
    /// Size of the file in bytes.
    pub size: u64,
    /// Runs of blocks, sorted: first block in the file, first block on the disk, number of blocks.
    pub runs: Vec<(u64, u64, u64)>,
}

pub struct Inode {
    pub mode: u16,
    pub size: u64,
    pub flags: u32,
    block: [u8; 60],
    #[allow(dead_code)] // nothing uses it yet; kept, see docs/OFFEN-WARNUNGEN.md
    pub mtime: u32,
    /// Owner (32 bits: low half at 2, high half at 0x78) and group (24, 0x7A).
    pub uid: u32,
    pub gid: u32,
}

impl Inode {
    pub fn is_dir(&self) -> bool {
        self.mode & 0xF000 == 0x4000
    }
    pub fn is_link(&self) -> bool {
        self.mode & 0xF000 == 0xA000
    }
}

// Fields of on-disk records (superblock, group descriptors, inodes, extents, directory entries): the
// disk is not trusted (a stick, a card), a field past the end of its record reads as 0 – no panic (K-07).
fn le16(b: &[u8], o: usize) -> u64 {
    crate::le::u16_at(b, o).map_or(0, u64::from)
}
fn le32(b: &[u8], o: usize) -> u64 {
    crate::le::u32_at(b, o).map_or(0, u64::from)
}

/// The extent entries of an extent node (header 12 bytes, then 12 bytes per entry): as many as the
/// header counts, but only those that lie inside the node (the count comes from the disk).
fn extent_entries(node: &[u8]) -> impl Iterator<Item = &[u8]> {
    let n = le16(node, 2) as usize;
    node.get(12..).unwrap_or_default().chunks_exact(12).take(n)
}

/// A superblock whose geometry the reader can work with without dividing by zero or reading past
/// a block (the same limits Linux checks at mount): block size 1–64 KiB, inode size a power of two
/// from 128 bytes up to a block, descriptor size a power of two from 32 to 1024 bytes up to a block,
/// blocks and inodes per group from 1 up to the bits of one bitmap block.
fn geometry_ok(bs_log: u64, isize: u64, dsize: u64, bpg: u64, ipg: u64) -> bool {
    let bs = 1024u64 << bs_log.min(6);
    bs_log <= 6 && isize.is_power_of_two() && (128..=bs).contains(&isize) && dsize.is_power_of_two() && (32..=1024.min(bs)).contains(&dsize) && (1..=bs * 8).contains(&bpg) && (1..=bs * 8).contains(&ipg)
}

/// Index nodes one walk of an extent tree reads at most: a tree whose index entries point to the
/// same node again and again would otherwise be read exponentially often.
/// 1024 leaves of 4 KiB hold 348 160 extents – far more than a real file has.
const EXTENT_NODES_MAX: u32 = 1024;
/// Deepest extent tree (Linux: `EXT4_MAX_EXTENT_DEPTH`).
const EXTENT_DEPTH_MAX: u64 = 5;

/// Whether `node` is an extent node of depth `depth` (magic and depth as Linux checks them).
fn extent_node_ok(node: &[u8], depth: u64) -> bool {
    le16(node, 0) == 0xF30A && le16(node, 6) == depth && depth <= EXTENT_DEPTH_MAX
}

/// Reads of up to this many bytes (one block of the largest size, a superblock, a group descriptor or
/// inode table block) get memory that is never refused (heap.rs: forced, freed again at once). The writer
/// changes the disk in several steps, each reading a block first: a refusal half way left an inode taken
/// whose entry was never written and its taking not undone (e2fsck: unattached inode, bitmap differences –
/// found by tools/kern-test/zuteilfehler.sh, OFFEN-PLAN P4.5). Larger reads (file data, whole directories)
/// may still be refused; they come before a change or are not part of one.
const FORCED_MAX: usize = 64 * 1024;

/// A zeroed buffer of `n` bytes: forced up to [`FORCED_MAX`], else refusable.
fn buffer(n: usize) -> Option<Vec<u8>> {
    if n <= FORCED_MAX {
        Some(alloc::vec![0u8; n])
    } else {
        crate::mem::try_vec(n)
    }
}

/// Reads that the disk refused, counted per disk (`read_errors`).
static READ_ERRORS: [core::sync::atomic::AtomicU64; 16] = [const { core::sync::atomic::AtomicU64::new(0) }; 16];

/// How many reads disk `disk` has refused so far. A lookup that found nothing while this number
/// grew did not learn that the name is missing - it could not read (fs.rs: `EIO`, not `ENOENT`).
pub fn read_errors(disk: usize) -> u64 {
    READ_ERRORS[disk % READ_ERRORS.len()].load(core::sync::atomic::Ordering::Relaxed)
}

fn rd(disk: usize, lba: u64, bytes: usize) -> Option<Vec<u8>> {
    let mut b = buffer(bytes.div_ceil(512) * 512)?;
    let mut bl = crate::driver::BLOCK.lock();
    if crate::driver::read_dev(&mut bl, disk, lba, &mut b).is_err() {
        READ_ERRORS[disk % READ_ERRORS.len()].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return None;
    }
    Some(b)
}

impl Ext4 {
    pub fn probe(disk: usize, part: u64) -> Option<Ext4> {
        let sb = rd(disk, part + 2, 1024)?;
        if le16(&sb, 56) != 0xEF53 {
            return None;
        }
        let incompat = le32(&sb, 96);
        let dsize = if incompat & 0x80 != 0 { le16(&sb, 254).max(32) } else { 32 };
        let first = le32(&sb, 20);
        let isize = if le32(&sb, 76) >= 1 { le16(&sb, 88) } else { 128 };
        if !geometry_ok(le32(&sb, 24), isize, dsize, le32(&sb, 32), le32(&sb, 40)) {
            return None;
        }
        let bs = 1024u64 << le32(&sb, 24);
        let blocks = le32(&sb, 4) | if incompat & 0x80 != 0 { le32(&sb, 0x150) << 32 } else { 0 };
        // every sector of the file system must be addressable (no overflow in `lba`)
        blocks.checked_mul(bs / 512)?.checked_add(part)?;
        if blocks <= first {
            return None;
        }
        let groups = blocks.saturating_sub(first).div_ceil(le32(&sb, 32).max(1));
        let geo = ultar_ext4::Geometry {
            block_size: bs,
            first_data: first,
            blocks_per_group: le32(&sb, 32),
            desc_per_block: bs / dsize,
            desc_blocks: groups.saturating_mul(dsize).div_ceil(bs),
            reserved_gdt: le16(&sb, 0xCE),
            sparse_super: le32(&sb, 100) & 1 != 0,
            backups: (le32(&sb, 92) & 0x200 != 0).then(|| [le32(&sb, 0x24C), le32(&sb, 0x250)]),
            first_meta_bg: (incompat & 0x10 != 0).then(|| le32(&sb, 0x104)),
        };
        Some(Ext4 { disk, part, bs, ipg: le32(&sb, 40), isize, dsize, geo, blocks, gd_cache: spin::Mutex::new(Vec::new()), reserved: spin::Mutex::new(Vec::new()), alloc_from: core::sync::atomic::AtomicU64::new(0), id: NEXT_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) })
    }

    /// The first sector of blocks `b..b + n`, `None` when they do not all lie inside the file
    /// system (block numbers come from the disk: unchecked, they overflowed – a panic in a debug
    /// kernel, a read of a wrapped-around sector in a release one; found by tools/fuzz).
    fn lba(&self, b: u64, n: u64) -> Option<u64> {
        if b.checked_add(n)? > self.blocks {
            return None;
        }
        Some(self.part + b * (self.bs / 512))
    }

    fn read_blocks(&self, b: u64, n: u64) -> Option<Vec<u8>> {
        rd(self.disk, self.lba(b, n)?, usize::try_from(n.checked_mul(self.bs)?).ok()?)
    }

    /// `n` metadata blocks from disk block `b` on, through [`CACHE`]: from there when all of
    /// them are cached, else read from the disk in one request and kept (when the run is small
    /// enough). The insert happens under the lock of the block devices that the read held, so a
    /// write – which drops its blocks under the same lock – cannot come between the two.
    fn meta_blocks(&self, b: u64, n: u64) -> Option<Vec<u8>> {
        let bs = self.bs as usize;
        let lba = self.lba(b, n)?;
        let total = usize::try_from(n).ok()?.checked_mul(bs)?;
        let key = |k: u64| ultar_ext4::cache::Key { dev: self.disk as u64, sector: lba + k * (self.bs / 512), owner: self.id };
        let cacheable = total <= CACHE_RUN_MAX;
        if cacheable {
            let mut out = buffer(total)?;
            let mut c = CACHE.lock();
            let all = (0..n).all(|k| c.get(key(k), |d| out[k as usize * bs..][..bs].copy_from_slice(d)).is_some());
            if all {
                return Some(out);
            }
        }
        let mut buf = buffer(total.div_ceil(512) * 512)?;
        let mut bl = crate::driver::BLOCK.lock();
        if crate::driver::read_dev(&mut bl, self.disk, lba, &mut buf).is_err() {
            READ_ERRORS[self.disk % READ_ERRORS.len()].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            return None;
        }
        if cacheable {
            // the cached blocks outlive the reader: they are the kernel's, not the group of the process
            // that happened to read first (HW-9 E3: a cell that read the ext4 root left 4112 bytes =
            // one 4-KiB block with its heap header charged to the removed cell)
            crate::heap::kernel(|| {
                let mut c = CACHE.lock();
                for k in 0..n {
                    let Some(mut one) = crate::mem::try_vec(bs) else { break };
                    one.copy_from_slice(&buf[k as usize * bs..][..bs]);
                    c.insert(key(k), one);
                }
            });
        }
        drop(bl);
        Some(buf)
    }

    /// A group descriptor block, from the cache when it was read before.
    fn gd_block(&self, b: u64) -> Option<Vec<u8>> {
        if let Some((_, d)) = self.gd_cache.lock().iter().find(|(n, _)| *n == b) {
            return Some(d.clone());
        }
        let d = self.read_blocks(b, 1)?;
        let mut c = self.gd_cache.lock();
        if c.len() < GD_CACHE_MAX {
            c.push((b, d.clone()));
        }
        Some(d)
    }

    /// Keeps the cache equal to the disk after `data` was written from block `b` on.
    fn gd_written(&self, b: u64, data: &[u8]) {
        let mut c = self.gd_cache.lock();
        for (n, d) in c.iter_mut() {
            if *n >= b && (*n - b) * self.bs < data.len() as u64 {
                let o = ((*n - b) * self.bs) as usize;
                let len = d.len().min(data.len() - o);
                d[..len].copy_from_slice(&data[o..o + len]);
            }
        }
    }

    /// `n` blocks from disk block `b` on (for [`crate::bigfile`]).
    pub fn blocks(&self, b: u64, n: u64) -> Option<Vec<u8>> {
        self.read_blocks(b, n)
    }

    /// Where the regular file at `path` lies on the disk, if it has at least `min` bytes and this
    /// file system has 4 KiB blocks and keeps the file in extents – so that parts of it can be
    /// read without reading all of it.
    pub fn layout(&self, path: &str, min: u64) -> Option<Layout> {
        let (_, ino) = self.lookup(path)?;
        let regular = ino.mode & 0xf000 == 0x8000;
        if !regular || ino.size < min || self.bs != 4096 || ino.flags & 0x80000 == 0 || ino.flags & 0x1000_0000 != 0 {
            return None;
        }
        let mut found = Vec::new();
        self.extents(&ino.block, &mut found);
        let mut runs: Vec<(u64, u64, u64)> = found.into_iter().filter(|e| !e.3).map(|e| (e.0, e.1, e.2)).collect();
        runs.sort_unstable();
        Some(Layout { size: ino.size, runs })
    }

    pub fn inode(&self, ino: u64) -> Option<Inode> {
        let g = ino.checked_sub(1)? / self.ipg;
        let idx = (ino - 1) % self.ipg;
        let doff = g * self.dsize;
        let d = self.gd_block(self.geo.desc_block(doff / self.bs))?;
        let o = (doff % self.bs) as usize;
        let mut table = le32(&d, o + 8);
        if self.dsize >= 64 {
            table |= le32(&d, o + 0x28) << 32;
        }
        let ioff = idx * self.isize;
        let b = self.meta_blocks(table.checked_add(ioff / self.bs)?, 1)?;
        let i = &b[(ioff % self.bs) as usize..];
        let mut block = [0u8; 60];
        block.copy_from_slice(&i[40..100]);
        let (uid, gid) = ((le16(i, 2) | le16(i, 0x78) << 16) as u32, (le16(i, 24) | le16(i, 0x7A) << 16) as u32);
        Some(Inode { mode: le16(i, 0) as u16, size: le32(i, 4) | le32(i, 108) << 32, flags: le32(i, 32) as u32, block, mtime: le32(i, 16) as u32, uid, gid })
    }

    /// (logischer Block, physischer Block, Anzahl, nicht initialisiert) of the tree whose root is
    /// `root` (the inode's 60 bytes).
    fn extents(&self, root: &[u8], out: &mut Vec<(u64, u64, u64, bool)>) {
        let mut budget = EXTENT_NODES_MAX;
        self.extent_walk(root, le16(root, 6), out, &mut budget);
    }

    fn extent_walk(&self, node: &[u8], d: u64, out: &mut Vec<(u64, u64, u64, bool)>, budget: &mut u32) {
        if !extent_node_ok(node, d) {
            return;
        }
        for e in extent_entries(node) {
            if d == 0 {
                let mut len = le16(e, 4);
                let uninit = len > 32768;
                if uninit {
                    len -= 32768;
                }
                out.push((le32(e, 0), le32(e, 8) | le16(e, 6) << 32, len, uninit));
            } else {
                let leaf = le32(e, 4) | le16(e, 8) << 32;
                let Some(left) = budget.checked_sub(1) else { return };
                *budget = left;
                if let Some(b) = self.meta_blocks(leaf, 1) {
                    self.extent_walk(&b, d - 1, out, budget);
                }
            }
        }
    }

    fn indirect(&self, blk: u64, level: u32, logical: &mut u64, max: u64, out: &mut Vec<(u64, u64, u64, bool)>) {
        let per = self.bs / 4;
        if blk == 0 {
            *logical += per.pow(level);
            return;
        }
        let Some(b) = self.meta_blocks(blk, 1) else { return };
        for k in 0..per as usize {
            if *logical >= max {
                return;
            }
            let p = le32(&b, k * 4);
            if level == 1 {
                if p != 0 {
                    out.push((*logical, p, 1, false));
                }
                *logical += 1;
            } else {
                self.indirect(p, level - 1, logical, max, out);
            }
        }
    }

    /// ganzen Inhalt lesen (höchstens `limit` Bytes)
    pub fn read(&self, ino: &Inode, limit: u64) -> Vec<u8> {
        self.read_with(ino, limit, false).unwrap_or_default()
    }

    /// Like [`Ext4::read`], but `None` when a block could not be read (an I/O error, or a block
    /// of a verified system partition that does not match its hash, verity.rs) – the caller
    /// reports `EIO` instead of handing out zeros.
    pub fn read_res(&self, ino: &Inode, limit: u64) -> Option<Vec<u8>> {
        self.read_with(ino, limit, false)
    }

    /// Like [`Ext4::read`]; `meta`: the content is metadata (a directory, a link's target) and
    /// goes through the cache ([`Ext4::meta_blocks`]), file data does not. `None` when a block
    /// could not be read.
    fn read_with(&self, ino: &Inode, limit: u64, meta: bool) -> Option<Vec<u8>> {
        let size = ino.size.min(limit) as usize;
        // the whole file is read into memory; refused memory is `None` like a block that cannot be
        // read – an empty result made a directory look empty to the writers (`dir_add` replaced the
        // directory with its new block alone, `unlink` removed a full directory, a name was added twice)
        let mut out = crate::mem::try_vec(size)?;
        if ino.flags & 0x1000_0000 != 0 {
            let n = size.min(60);
            out[..n].copy_from_slice(&ino.block[..n]);
            return Some(out);
        }
        let mut ex = Vec::new();
        if ino.flags & 0x80000 != 0 {
            self.extents(&ino.block, &mut ex);
        } else {
            let nblocks = (size as u64).div_ceil(self.bs);
            for k in 0..12u64 {
                let p = le32(&ino.block, k as usize * 4);
                if p != 0 && k < nblocks {
                    ex.push((k, p, 1, false));
                }
            }
            let mut l = 12;
            for (lvl, idx) in [(1u32, 12usize), (2, 13), (3, 14)] {
                if l < nblocks {
                    self.indirect(le32(&ino.block, idx * 4), lvl, &mut l, nblocks, &mut ex);
                }
            }
        }
        for (lb, pb, len, uninit) in ex {
            let start = (lb * self.bs) as usize;
            if uninit || start >= size {
                continue;
            }
            // in Stücken zu höchstens 4 MB lesen
            let mut done = 0u64;
            while done < len {
                let n = (len - done).min((4 << 20) / self.bs);
                let s = start + (done * self.bs) as usize;
                if s >= size {
                    break;
                }
                let b = if meta { self.meta_blocks(pb + done, n) } else { self.read_blocks(pb + done, n) };
                let b = b?;
                let m = b.len().min(size - s);
                out[s..s + m].copy_from_slice(&b[..m]);
                done += n;
            }
        }
        Some(out)
    }

    /// Verzeichniseinträge: (Name, Inode-Nummer, Typ); empty when the directory cannot be read – only
    /// for looking a name up. Whoever changes the directory uses [`Ext4::entries`].
    pub fn list(&self, dir: &Inode) -> Vec<(String, u64, u8)> {
        self.entries(dir).unwrap_or_default()
    }

    /// Directory entries, or `None` when the directory cannot be read (an I/O error or refused memory).
    pub fn entries(&self, dir: &Inode) -> Option<Vec<(String, u64, u8)>> {
        let data = self.read_with(dir, 64 << 20, true)?;
        let mut out = Vec::new();
        let mut o = 0usize;
        while o + 8 <= data.len() {
            let ino = le32(&data, o);
            let rec = le16(&data, o + 4) as usize;
            let nl = data[o + 6] as usize;
            let t = data[o + 7];
            if rec < 8 {
                break;
            }
            if ino != 0 && o + 8 + nl <= data.len() {
                let name = String::from_utf8_lossy(&data[o + 8..o + 8 + nl]).into_owned();
                if name != "." && name != ".." {
                    out.push((name, ino, t));
                }
            }
            o += rec;
        }
        Some(out)
    }

    fn link_target(&self, ino: &Inode) -> String {
        let d = if ino.size < 60 && ino.flags & 0x80000 == 0 { ino.block[..ino.size as usize].to_vec() } else { self.read_with(ino, 4096, true).unwrap_or_default() };
        String::from_utf8_lossy(&d).into_owned()
    }

    /// Target of the symbolic link at `path` (relative to this file system's root) without following
    /// it; `None` if the last component is not a link.
    pub fn link_at(&self, path: &str) -> Option<String> {
        let path = path.trim_matches('/');
        let (dir, name) = match path.rfind('/') {
            Some(i) => (&path[..i], &path[i + 1..]),
            None => ("", path),
        };
        if name.is_empty() {
            return None;
        }
        let (_, parent) = self.lookup(dir)?;
        if !parent.is_dir() {
            return None;
        }
        let entry = self.list(&parent).into_iter().find(|e| e.0 == name)?;
        let node = self.inode(entry.1)?;
        node.is_link().then(|| self.link_target(&node))
    }

    /// Pfad (relativ zur Wurzel dieses Dateisystems) auflösen, Verknüpfungen folgen
    pub fn lookup(&self, path: &str) -> Option<(u64, Inode)> {
        let mut comps: Vec<String> = path.split('/').filter(|s| !s.is_empty()).map(String::from).collect();
        comps.reverse();
        let mut stack: Vec<u64> = vec![2];
        let mut cur = (2u64, self.inode(2)?);
        let mut links = 0;
        while let Some(c) = comps.pop() {
            if c == "." {
                continue;
            }
            if c == ".." {
                if stack.len() > 1 {
                    stack.pop();
                }
                // the stack starts with the root (2) and never loses its last entry
                let i = stack.last().copied().unwrap_or(2);
                cur = (i, self.inode(i)?);
                continue;
            }
            if !cur.1.is_dir() {
                return None;
            }
            let e = self.list(&cur.1).into_iter().find(|e| e.0 == c)?;
            let node = self.inode(e.1)?;
            if node.is_link() {
                links += 1;
                if links > 40 {
                    return None;
                }
                let t = self.link_target(&node);
                if t.starts_with('/') {
                    stack.truncate(1);
                    cur = (2, self.inode(2)?);
                }
                for p in t.split('/').filter(|s| !s.is_empty()).rev() {
                    comps.push(String::from(p));
                }
                continue;
            }
            stack.push(e.1);
            cur = (e.1, node);
        }
        Some(cur)
    }
}

// ------------------------------------------------------------------ Schreiben
//
// Ohne Journal, aber mit allen Prüfsummen (metadata_csum): Superblock, Gruppendeskriptoren, Bitmaps,
// Inodes, Verzeichnisblöcke. Dateien bekommen bis zu 4 Extents direkt im Inode. Verzeichnisse mit
// HTree-Index werden nicht verändert (dann bleibt die Datei in der RAM-Schicht).

static CRC_TAB: spin::Once<[u32; 256]> = spin::Once::new();

fn crc32c(mut crc: u32, data: &[u8]) -> u32 {
    let t = CRC_TAB.call_once(|| {
        let mut t = [0u32; 256];
        for i in 0..256u32 {
            let mut c = i;
            for _ in 0..8 {
                c = if c & 1 != 0 { (c >> 1) ^ 0x82F6_3B78 } else { c >> 1 };
            }
            t[i as usize] = c;
        }
        t
    });
    for &b in data {
        crc = t[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

fn put16(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
}
fn put32(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

fn wr(disk: usize, lba: u64, data: &[u8]) -> Option<()> {
    let mut bl = crate::driver::BLOCK.lock();
    match crate::driver::write_dev(&mut bl, disk, lba, data) {
        Ok(()) => Some(()),
        Err(e) => {
            // the caller only knows "Schreibfehler": the device's own reason goes to the log
            crate::kprintln!("{}", crate::msg::ext4_device_write(disk, lba, data.len(), &e));
            None
        }
    }
}

pub type WResult<T> = core::result::Result<T, &'static str>;
/// Error text of a full file system (the caller maps it to `ENOSPC`).
pub const NO_SPACE: &str = crate::msg::EXT4_NO_SPACE;
/// The parent directory of a new entry is missing.
pub const NO_DIR: &str = crate::msg::EXT4_NO_DIR;
/// The parent of a new entry is not a directory.
pub const NOT_DIR: &str = crate::msg::EXT4_NOT_DIR;
/// A directory that a change must read could not be read (an I/O error or refused memory): the change
/// is not made – deciding on an empty listing instead added names twice or dropped whole directories.
pub const READ_FAILED: &str = crate::msg::EXT4_READ;
/// A name the directory cannot hold (empty, longer than 255 bytes; the caller maps it to `ENAMETOOLONG`).
pub const BAD_NAME: &str = crate::msg::EXT4_BAD_NAME;

impl Ext4 {
    fn sb(&self) -> Option<Vec<u8>> {
        rd(self.disk, self.part + 2, 1024)
    }
    fn write_sb(&self, sb: &mut [u8]) -> Option<()> {
        if self.csum(sb) {
            let c = crc32c(!0, &sb[..0x3FC]);
            put32(sb, 0x3FC, c as u64);
        }
        wr(self.disk, self.part + 2, sb)
    }
    fn csum(&self, sb: &[u8]) -> bool {
        le32(sb, 100) & 0x400 != 0
    }
    fn seed(&self, sb: &[u8]) -> u32 {
        if le32(sb, 96) & 0x2000 != 0 {
            le32(sb, 0x270) as u32
        } else {
            crc32c(!0, &sb[104..120])
        }
    }
    fn block(&self, b: u64) -> WResult<Vec<u8>> {
        self.read_blocks(b, 1).ok_or("Lesefehler")
    }
    fn put_block(&self, b: u64, data: &[u8]) -> WResult<()> {
        let lba = self.lba(b, (data.len() as u64).div_ceil(self.bs)).ok_or("Schreibfehler")?;
        wr(self.disk, lba, data).ok_or("Schreibfehler")?;
        self.gd_written(b, data);
        Ok(())
    }
    /// Blocks per group and first data block of `sb`, checked as in [`Ext4::probe`] (every change
    /// reads the superblock again, and the bitmaps are indexed with them).
    fn bpg_first(&self, sb: &[u8]) -> WResult<(u64, u64)> {
        let bpg = le32(sb, 32);
        if !(1..=self.bs * 8).contains(&bpg) {
            return Err(READ_FAILED);
        }
        Ok((bpg, le32(sb, 20)))
    }
    fn groups(&self, sb: &[u8]) -> u64 {
        let blocks = le32(sb, 4) | if le32(sb, 96) & 0x80 != 0 { le32(sb, 0x150) << 32 } else { 0 };
        blocks.saturating_sub(le32(sb, 20)).div_ceil(le32(sb, 32).max(1))
    }
    /// Gruppendeskriptor lesen: (Blocknummer, Versatz, Block)
    fn gd(&self, g: u64) -> WResult<(u64, usize, Vec<u8>)> {
        let off = g * self.dsize;
        let b = self.geo.desc_block(off / self.bs);
        Ok((b, (off % self.bs) as usize, self.gd_block(b).ok_or("Lesefehler")?))
    }
    fn gd_field(d: &[u8], o: usize, lo: usize, hi: usize, wide: bool, bits: u32) -> u64 {
        let l = if bits == 16 { le16(d, o + lo) } else { le32(d, o + lo) };
        if wide {
            l | (if bits == 16 { le16(d, o + hi) } else { le32(d, o + hi) }) << bits
        } else {
            l
        }
    }
    fn gd_csum(&self, sb: &[u8], g: u64, blk: &mut [u8], o: usize) {
        if !self.csum(sb) {
            return;
        }
        let ds = self.dsize as usize;
        let mut d = blk[o..o + ds].to_vec();
        d[0x1E] = 0;
        d[0x1F] = 0;
        let c = crc32c(crc32c(self.seed(sb), &(g as u32).to_le_bytes()), &d);
        put16(blk, o + 0x1E, (c & 0xffff) as u64);
    }

    /// `n` Blöcke belegen (möglichst zusammenhängend): Liste (Start, Länge)
    /// The block bitmap of a group that is still BLOCK_UNINIT, as the kernel and e2fsck derive it:
    /// superblock backup and descriptor blocks (with the reserved ones), every bitmap and inode
    /// table of any group that lies in this group (flex_bg), and the bits past the group's end.
    /// With `meta_bg` and `sparse_super2` too ([`ultar_ext4::Geometry::overhead`], OFFEN-PLAN 3.14).
    fn init_block_bitmap(&self, sb: &[u8], g: u64) -> WResult<Option<Vec<u8>>> {
        let ((bpg, first), wide) = (self.bpg_first(sb)?, self.dsize >= 64);
        let groups = self.groups(sb);
        let start = first + g * bpg;
        let total = le32(sb, 4) | if le32(sb, 96) & 0x80 != 0 { le32(sb, 0x150) << 32 } else { 0 };
        let in_group = bpg.min(total.saturating_sub(start));
        let mut bm = alloc::vec![0u8; self.bs as usize];
        let mut mark = |b: u64| {
            if (start..start + in_group).contains(&b) {
                let i = b - start;
                bm[(i / 8) as usize] |= 1 << (i % 8);
            }
        };
        for (at, n) in self.geo.overhead(g) {
            (at..at + n).for_each(&mut mark);
        }
        let itable = (le32(sb, 40) * self.isize).div_ceil(self.bs);
        // every group's bitmaps and inode table, one descriptor block at a time (a copy of the block per
        // group made this a walk of 7442 copies for every new group of a 930-GiB disk)
        let per = self.bs / self.dsize;
        for blk in 0..groups.div_ceil(per) {
            let d = self.gd_block(self.geo.desc_block(blk)).ok_or("Lesefehler")?;
            for k in 0..per.min(groups - blk * per) {
                let o = (k * self.dsize) as usize;
                mark(Self::gd_field(&d, o, 0, 0x20, wide, 32));
                mark(Self::gd_field(&d, o, 4, 0x24, wide, 32));
                // only the part inside this group: the start and length come from the disk (a walk of
                // up to 2^38 blocks otherwise)
                let it = Self::gd_field(&d, o, 8, 0x28, wide, 32);
                (it.max(start)..it.saturating_add(itable).min(start + in_group)).for_each(&mut mark);
            }
        }
        for i in in_group..self.bs * 8 {
            bm[(i / 8) as usize] |= 1 << (i % 8);
        }
        Ok(Some(bm))
    }

    fn alloc_blocks(&self, n: u64) -> WResult<Vec<(u64, u64)>> {
        self.alloc_blocks_mode(n, true)
    }

    /// Reserved runs inside blocks `start..start + len` (relative to `start`).
    fn reserved_in(&self, start: u64, len: u64) -> Vec<(u64, u64)> {
        let end = start + len;
        self.reserved
            .lock()
            .iter()
            .filter(|r| r.0 < end && r.0 + r.1 > start)
            .map(|r| (r.0.max(start) - start, (r.0 + r.1).min(end) - r.0.max(start)))
            .collect()
    }

    /// How many of the blocks `start..start + len` are held in memory.
    fn reserved_count(&self, start: u64, len: u64) -> u64 {
        let end = start + len;
        self.reserved.lock().iter().filter(|r| r.0 < end && r.0 + r.1 > start).map(|r| (r.0 + r.1).min(end) - r.0.max(start)).sum()
    }

    /// Reserved `runs` that are not needed after all: out of the reservation, and the search for free
    /// blocks starts no later than at the first of them.
    fn give_back(&self, runs: &[(u64, u64)]) {
        self.unreserve(runs);
        if let Some(lowest) = runs.iter().map(|r| r.0).min() {
            self.alloc_from.fetch_min(lowest, core::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Blocks held in memory only (see [`Ext4::reserved`]).
    fn reserved_total(&self) -> u64 {
        self.reserved.lock().iter().map(|r| r.1).sum()
    }

    fn reserve(&self, runs: &[(u64, u64)]) {
        let mut r = self.reserved.lock();
        for &(start, len) in runs {
            match r.last_mut() {
                Some(l) if l.0 + l.1 == start => l.1 += len,
                _ => r.push((start, len)),
            }
        }
    }

    /// Takes `runs` out of the reservation (any part of a reserved run; adjacent runs of the
    /// caller were merged, so the pieces need not match).
    fn unreserve(&self, runs: &[(u64, u64)]) {
        let mut r = self.reserved.lock();
        for &(start, len) in runs {
            let end = start + len;
            let mut kept = Vec::with_capacity(r.len() + 1);
            for &(a, l) in r.iter() {
                let b = a + l;
                if b <= start || a >= end {
                    kept.push((a, l));
                    continue;
                }
                if a < start {
                    kept.push((a, start - a));
                }
                if b > end {
                    kept.push((end, b - end));
                }
            }
            *r = kept;
        }
    }

    /// `n` blocks, as contiguous as possible. `mark`: taken on the disk at once (bitmap, group,
    /// superblock); otherwise only reserved in memory ([`Ext4::reserved`]) – the caller marks them
    /// with [`Ext4::commit_runs`] or gives them back with [`Ext4::unreserve`]. Reserved blocks are
    /// never handed out twice.
    fn alloc_blocks_mode(&self, mut n: u64, mark: bool) -> WResult<Vec<(u64, u64)>> {
        let mut sb = self.sb().ok_or("Lesefehler")?;
        let (bpg, first) = self.bpg_first(&sb)?;
        let wide = self.dsize >= 64;
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let total = n;
        let groups = self.groups(&sb);
        // the walk starts at the first group that can have a free block and goes once around
        let from = (self.alloc_from.load(core::sync::atomic::Ordering::Relaxed).saturating_sub(first) / bpg).min(groups.saturating_sub(1));
        let mut last = from;
        ALLOC_CALLS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        for g in (from..groups).chain(0..from) {
            if n == 0 {
                break;
            }
            let (db, o, mut dblk) = self.gd(g)?;
            let free = Self::gd_field(&dblk, o, 12, 0x2C, wide, 16);
            // nothing free, or everything free is held for unfinished files: no need to read the bitmap
            if free <= self.reserved_count(first + g * bpg, bpg) {
                continue;
            }
            let bmb = Self::gd_field(&dblk, o, 0, 0x20, wide, 32);
            ALLOC_BITMAPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            // BLOCK_UNINIT: the bitmap on disk was never written; build it (written below, with
            // the flag cleared, once a block of the group is taken)
            let uninit = le16(&dblk, o + 18) & 2 != 0;
            let mut bm = if uninit {
                match self.init_block_bitmap(&sb, g)? {
                    Some(b) => b,
                    None => continue,
                }
            } else {
                self.block(bmb)?
            };
            if uninit {
                let flags = le16(&dblk, o + 18) & !2;
                put16(&mut dblk, o + 18, flags);
            }
            // what is free here: the bitmap without the blocks held in memory for unfinished files
            let mut scan = bm.clone();
            for (a, l) in self.reserved_in(first + g * bpg, bpg) {
                for i in a..a + l {
                    scan[(i / 8) as usize] |= 1 << (i % 8);
                }
            }
            let mut taken = 0u64;
            let mut i = 0u64;
            while i < bpg && n > 0 {
                if scan[(i / 8) as usize] & (1 << (i % 8)) == 0 {
                    let start = i;
                    while i < bpg && n > 0 && scan[(i / 8) as usize] & (1 << (i % 8)) == 0 && i - start < 32768 {
                        scan[(i / 8) as usize] |= 1 << (i % 8);
                        bm[(i / 8) as usize] |= 1 << (i % 8);
                        i += 1;
                        n -= 1;
                        taken += 1;
                    }
                    let abs = first + g * bpg + start;
                    match runs.last_mut() {
                        Some(l) if l.0 + l.1 == abs && l.1 + (i - start) <= 32768 => l.1 += i - start,
                        _ => runs.push((abs, i - start)),
                    }
                } else {
                    i += 1;
                }
            }
            if taken > 0 {
                last = g;
            }
            if taken == 0 || !mark {
                continue;
            }
            self.put_block(bmb, &bm)?;
            let nf = free.saturating_sub(taken);
            put16(&mut dblk, o + 12, nf & 0xffff);
            if wide {
                put16(&mut dblk, o + 0x2C, nf >> 16);
            }
            if self.csum(&sb) {
                let c = crc32c(self.seed(&sb), &bm[..(bpg / 8) as usize]);
                put16(&mut dblk, o + 24, (c & 0xffff) as u64);
                if wide {
                    put16(&mut dblk, o + 0x38, (c >> 16) as u64);
                }
            }
            self.gd_csum(&sb, g, &mut dblk, o);
            self.put_block(db, &dblk)?;
        }
        if n > 0 && !mark {
            return Err(NO_SPACE);
        }
        if n == 0 {
            // every group walked before the last one that gave blocks is full now
            self.alloc_from.store(first + last * bpg, core::sync::atomic::Ordering::Relaxed);
        }
        if !mark {
            self.reserve(&runs);
            return Ok(runs);
        }
        if n > 0 {
            // zurückgeben, was schon belegt wurde: the superblock counts it as taken first, so that
            // giving it back does not leave it counted free twice (statfs showed room that was not there)
            let fb = le32(&sb, 12) | le32(&sb, 0x158) << 32;
            let nf = fb.saturating_sub(total - n);
            put32(&mut sb, 12, nf);
            put32(&mut sb, 0x158, nf >> 32);
            let _ = self.write_sb(&mut sb);
            let _ = self.free_runs(&runs);
            return Err(NO_SPACE);
        }
        let fb = le32(&sb, 12) | le32(&sb, 0x158) << 32;
        let nf = fb.saturating_sub(total);
        put32(&mut sb, 12, nf);
        put32(&mut sb, 0x158, nf >> 32);
        self.write_sb(&mut sb).ok_or("Schreibfehler")?;
        Ok(runs)
    }

    fn free_runs(&self, runs: &[(u64, u64)]) -> WResult<()> {
        self.set_runs(runs, false)
    }

    /// Marks reserved `runs` used on the disk ([`Ext4::alloc_blocks_mode`] without `mark`) and
    /// takes them out of the reservation – the moment a large file is finished.
    fn commit_runs(&self, runs: &[(u64, u64)]) -> WResult<()> {
        let done = self.set_runs(runs, true);
        self.unreserve(runs);
        done
    }

    /// Sets (`used`) or clears the bits of blocks `b..end` that lie in group `g` (groups of `bpg`
    /// blocks from block `first`) in its bitmap `bm`; the next block and the bits that changed.
    fn flip_bits(bm: &mut [u8], mut b: u64, end: u64, (first, bpg, g): (u64, u64, u64), used: bool) -> (u64, u64) {
        let mut changed = 0;
        while b < end && (b - first) / bpg == g {
            let i = (b - first) % bpg;
            let (byte, bit) = ((i / 8) as usize, 1u8 << (i % 8));
            if (bm[byte] & bit != 0) != used {
                bm[byte] ^= bit;
                changed += 1;
            }
            b += 1;
        }
        (b, changed)
    }

    /// Clears (`used` false: frees) or sets (`used` true) the bits of `runs` in the block bitmaps,
    /// with the free counts of the groups and the superblock.
    fn set_runs(&self, runs: &[(u64, u64)], used: bool) -> WResult<()> {
        let mut sb = self.sb().ok_or("Lesefehler")?;
        let (bpg, first) = self.bpg_first(&sb)?;
        let wide = self.dsize >= 64;
        let mut freed = 0u64;
        let mut taken_all = 0u64;
        for &(start, len) in runs {
            if !used {
                // freed blocks are found again: the search starts no later than here
                self.alloc_from.fetch_min(start, core::sync::atomic::Ordering::Relaxed);
            }
            // runs come from extent trees on the disk: only blocks of the file system are freed
            let mut b = start.max(first);
            let end = start.saturating_add(len).min(self.blocks);
            while b < end {
                let g = (b - first) / bpg;
                let (db, o, mut dblk) = self.gd(g)?;
                let bmb = Self::gd_field(&dblk, o, 0, 0x20, wide, 32);
                // a reserved block may lie in a group whose bitmap was never written (BLOCK_UNINIT)
                let uninit = used && le16(&dblk, o + 18) & 2 != 0;
                let mut bm = if uninit {
                    let Some(bm) = self.init_block_bitmap(&sb, g)? else { return Err(READ_FAILED) };
                    let flags = le16(&dblk, o + 18) & !2;
                    put16(&mut dblk, o + 18, flags);
                    bm
                } else {
                    self.block(bmb)?
                };
                let (next, n) = Self::flip_bits(&mut bm, b, end, (first, bpg, g), used);
                b = next;
                let (k, t) = if used { (0, n) } else { (n, 0) };
                self.put_block(bmb, &bm)?;
                let nf = (Self::gd_field(&dblk, o, 12, 0x2C, wide, 16) + k).saturating_sub(t);
                taken_all += t;
                put16(&mut dblk, o + 12, nf & 0xffff);
                if wide {
                    put16(&mut dblk, o + 0x2C, nf >> 16);
                }
                if self.csum(&sb) {
                    let c = crc32c(self.seed(&sb), &bm[..(bpg / 8) as usize]);
                    put16(&mut dblk, o + 24, (c & 0xffff) as u64);
                    if wide {
                        put16(&mut dblk, o + 0x38, (c >> 16) as u64);
                    }
                }
                self.gd_csum(&sb, g, &mut dblk, o);
                self.put_block(db, &dblk)?;
                freed += k;
            }
        }
        let fb = ((le32(&sb, 12) | le32(&sb, 0x158) << 32) + freed).saturating_sub(taken_all);
        put32(&mut sb, 12, fb);
        put32(&mut sb, 0x158, fb >> 32);
        self.write_sb(&mut sb).ok_or("Schreibfehler")?;
        Ok(())
    }

    /// Inode belegen (`dir`: Verzeichnis zählen)
    fn alloc_inode(&self, dir: bool) -> WResult<u64> {
        let mut sb = self.sb().ok_or("Lesefehler")?;
        let ipg = self.ipg;
        let first_ino = if le32(&sb, 76) >= 1 { le32(&sb, 84) } else { 11 };
        let wide = self.dsize >= 64;
        for g in 0..self.groups(&sb) {
            let (db, o, mut dblk) = self.gd(g)?;
            let flags = le16(&dblk, o + 18);
            let free = Self::gd_field(&dblk, o, 14, 0x2E, wide, 16);
            if free == 0 {
                continue;
            }
            let bmb = Self::gd_field(&dblk, o, 4, 0x24, wide, 32);
            // INODE_UNINIT (a group a growth added): the bitmap on disk was never written – all
            // inodes free, the bits past the group's inodes set; written below with the flag
            // cleared. The inode table is not zeroed: every inode below `itable_unused` is
            // written whole before it is used (new_inode).
            let mut bm = if flags & 1 != 0 {
                let mut b = alloc::vec![0u8; self.bs as usize];
                for i in ipg..self.bs * 8 {
                    b[(i / 8) as usize] |= 1 << (i % 8);
                }
                put16(&mut dblk, o + 18, flags & !1);
                b
            } else {
                self.block(bmb)?
            };
            for i in 0..ipg {
                let ino = g * ipg + i + 1;
                if ino < first_ino || bm[(i / 8) as usize] & (1 << (i % 8)) != 0 {
                    continue;
                }
                bm[(i / 8) as usize] |= 1 << (i % 8);
                self.put_block(bmb, &bm)?;
                put16(&mut dblk, o + 14, (free - 1) & 0xffff);
                if wide {
                    put16(&mut dblk, o + 0x2E, (free - 1) >> 16);
                }
                if dir {
                    let d = Self::gd_field(&dblk, o, 16, 0x30, wide, 16) + 1;
                    put16(&mut dblk, o + 16, d & 0xffff);
                    if wide {
                        put16(&mut dblk, o + 0x30, d >> 16);
                    }
                }
                // nicht benutzte Inode-Tabelle verkleinern, falls nötig
                let unused = Self::gd_field(&dblk, o, 28, 0x32, wide, 16);
                if i + 1 > ipg.saturating_sub(unused) {
                    let nu = ipg - (i + 1);
                    put16(&mut dblk, o + 28, nu & 0xffff);
                    if wide {
                        put16(&mut dblk, o + 0x32, nu >> 16);
                    }
                }
                if self.csum(&sb) {
                    let c = crc32c(self.seed(&sb), &bm[..(ipg / 8) as usize]);
                    put16(&mut dblk, o + 26, (c & 0xffff) as u64);
                    if wide {
                        put16(&mut dblk, o + 0x3A, (c >> 16) as u64);
                    }
                }
                self.gd_csum(&sb, g, &mut dblk, o);
                self.put_block(db, &dblk)?;
                // the counters come from the disk: one that is already 0 stays 0 (found by tools/fuzz)
                let fi = le32(&sb, 16).saturating_sub(1);
                put32(&mut sb, 16, fi);
                self.write_sb(&mut sb).ok_or("Schreibfehler")?;
                return Ok(ino);
            }
        }
        Err("keine freien Inodes")
    }

    fn free_inode(&self, ino: u64, dir: bool) -> WResult<()> {
        let mut sb = self.sb().ok_or("Lesefehler")?;
        let g = ino.checked_sub(1).ok_or(READ_FAILED)? / self.ipg;
        let i = (ino - 1) % self.ipg;
        let wide = self.dsize >= 64;
        let (db, o, mut dblk) = self.gd(g)?;
        let bmb = Self::gd_field(&dblk, o, 4, 0x24, wide, 32);
        let mut bm = self.block(bmb)?;
        bm[(i / 8) as usize] &= !(1 << (i % 8));
        self.put_block(bmb, &bm)?;
        let free = Self::gd_field(&dblk, o, 14, 0x2E, wide, 16) + 1;
        put16(&mut dblk, o + 14, free & 0xffff);
        if wide {
            put16(&mut dblk, o + 0x2E, free >> 16);
        }
        if dir {
            let d = Self::gd_field(&dblk, o, 16, 0x30, wide, 16).saturating_sub(1);
            put16(&mut dblk, o + 16, d & 0xffff);
            if wide {
                put16(&mut dblk, o + 0x30, d >> 16);
            }
        }
        if self.csum(&sb) {
            let c = crc32c(self.seed(&sb), &bm[..(self.ipg / 8) as usize]);
            put16(&mut dblk, o + 26, (c & 0xffff) as u64);
            if wide {
                put16(&mut dblk, o + 0x3A, (c >> 16) as u64);
            }
        }
        self.gd_csum(&sb, g, &mut dblk, o);
        self.put_block(db, &dblk)?;
        let fi = le32(&sb, 16) + 1;
        put32(&mut sb, 16, fi);
        self.write_sb(&mut sb).ok_or("Schreibfehler")?;
        Ok(())
    }

    /// rohes Inode lesen: (Block, Versatz, Block-Inhalt)
    fn raw_inode(&self, ino: u64) -> WResult<(u64, usize, Vec<u8>)> {
        let g = ino.checked_sub(1).ok_or("Lesefehler")? / self.ipg;
        let idx = (ino - 1) % self.ipg;
        let (_, o, d) = self.gd(g)?;
        let mut table = le32(&d, o + 8);
        if self.dsize >= 64 {
            table |= le32(&d, o + 0x28) << 32;
        }
        let ioff = idx * self.isize;
        let b = table.checked_add(ioff / self.bs).ok_or("Lesefehler")?;
        Ok((b, (ioff % self.bs) as usize, self.block(b)?))
    }

    fn inode_seed(&self, sb: &[u8], ino: u64, raw: &[u8]) -> u32 {
        let c = crc32c(self.seed(sb), &(ino as u32).to_le_bytes());
        crc32c(c, &raw[0x64..0x68])
    }

    /// Inode zurückschreiben (Prüfsumme neu)
    fn put_inode(&self, ino: u64, raw: &mut [u8]) -> WResult<()> {
        let sb = self.sb().ok_or("Lesefehler")?;
        let isz = self.isize as usize;
        if self.csum(&sb) {
            raw[0x7C] = 0;
            raw[0x7D] = 0;
            let hi = isz > 128 && le16(raw, 0x80) >= 4;
            if hi {
                raw[0x82] = 0;
                raw[0x83] = 0;
            }
            let c = crc32c(self.inode_seed(&sb, ino, raw), &raw[..isz]);
            put16(raw, 0x7C, (c & 0xffff) as u64);
            if hi {
                put16(raw, 0x82, (c >> 16) as u64);
            }
        }
        let (b, o, mut blk) = self.raw_inode(ino)?;
        blk[o..o + isz].copy_from_slice(&raw[..isz]);
        self.put_block(b, &blk)
    }

    fn get_raw(&self, ino: u64) -> WResult<Vec<u8>> {
        let (_, o, blk) = self.raw_inode(ino)?;
        Ok(blk[o..o + self.isize as usize].to_vec())
    }

    /// alle Blöcke eines Inodes (Daten und Extent-Baum) für die Freigabe sammeln
    fn inode_blocks(&self, raw: &[u8]) -> Vec<(u64, u64)> {
        let flags = le32(raw, 32);
        let mut out = Vec::new();
        if flags & 0x1000_0000 != 0 {
            return out;
        }
        // a fast symbolic link keeps its target in i_block and owns no block (i_blocks 0): those
        // bytes are no block pointers and must never be freed as such
        if le16(raw, 0) & 0xF000 == 0xA000 && flags & 0x80000 == 0 && le32(raw, 0x1C) == 0 {
            return out;
        }
        if flags & 0x80000 != 0 {
            fn walk(fs: &Ext4, node: &[u8], out: &mut Vec<(u64, u64)>, d: u64, budget: &mut u32) {
                if !extent_node_ok(node, d) {
                    return;
                }
                for e in extent_entries(node) {
                    if d == 0 {
                        let mut len = le16(e, 4);
                        if len > 32768 {
                            len -= 32768;
                        }
                        out.push((le32(e, 8) | le16(e, 6) << 32, len));
                    } else {
                        let leaf = le32(e, 4) | le16(e, 8) << 32;
                        let Some(left) = budget.checked_sub(1) else { return };
                        *budget = left;
                        out.push((leaf, 1));
                        if let Some(b) = fs.read_blocks(leaf, 1) {
                            walk(fs, &b, out, d - 1, budget);
                        }
                    }
                }
            }
            let mut budget = EXTENT_NODES_MAX;
            walk(self, &raw[40..100], &mut out, le16(raw, 46), &mut budget);
        } else {
            // klassische Blockzeiger: nur direkte Blöcke (ältere Dateien), Rest bleibt belegt
            for k in 0..12 {
                let p = le32(raw, 40 + k * 4);
                if p != 0 {
                    out.push((p, 1));
                }
            }
        }
        out
    }

    /// Extents per leaf block of an extent tree (the 4-byte checksum tail stays free).
    fn leaf_capacity(&self) -> usize {
        (self.bs as usize - 12 - 4) / 12
    }

    /// Writes an extent node: header (magic, entries, `max`, `depth`) and entries. Leaf entries
    /// map logical blocks to `runs` (from logical block `first`); index entries (depth 1) point to
    /// the leaf blocks in `runs` (start = leaf block, len = extents in that leaf).
    fn extent_node(node: &mut [u8], runs: &[(u64, u64)], first: u64, max: usize, depth: u64) {
        put16(node, 0, 0xF30A);
        put16(node, 2, runs.len() as u64);
        put16(node, 4, max as u64);
        put16(node, 6, depth);
        let mut logical = first;
        for (k, &(start, len)) in runs.iter().enumerate() {
            let o = 12 + k * 12;
            put32(node, o, logical);
            if depth == 0 {
                put16(node, o + 4, len);
                put16(node, o + 6, start >> 32);
                put32(node, o + 8, start);
            } else {
                put32(node, o + 4, start);
                put16(node, o + 8, start >> 32);
            }
            logical += if depth == 0 { len } else { 0 };
        }
    }

    /// Writes an index node: header (magic, entries, `max`, `depth`) and the entries
    /// `(child block, first logical block below it)`.
    fn index_node(node: &mut [u8], entries: &[(u64, u64)], max: usize, depth: u64) {
        put16(node, 0, 0xF30A);
        put16(node, 2, entries.len() as u64);
        put16(node, 4, max as u64);
        put16(node, 6, depth);
        for (k, &(child, first)) in entries.iter().enumerate() {
            let o = 12 + k * 12;
            put32(node, o, first);
            put32(node, o + 4, child);
            put16(node, o + 8, child >> 32);
        }
    }

    /// One block of an extent tree with its checksum tail: a leaf over the runs `entries` from
    /// logical block `first` (`depth` 0), else an index node over `(child block, first)` entries.
    fn tree_block(&self, sb: &[u8], ino: u64, raw: &[u8], entries: &[(u64, u64)], first: u64, depth: u64) -> Vec<u8> {
        let per = self.leaf_capacity();
        let mut blk = alloc::vec![0u8; self.bs as usize];
        if depth == 0 {
            Self::extent_node(&mut blk, entries, first, per, 0);
        } else {
            Self::index_node(&mut blk, entries, per, depth);
        }
        let tail = 12 + 12 * per;
        if self.csum(sb) {
            let c = crc32c(self.inode_seed(sb, ino, raw), &blk[..tail]);
            put32(&mut blk, tail, c as u64);
        }
        blk
    }

    /// The 60-byte extent root of the inode for `runs`, and the tree blocks it needs. Up to 4
    /// runs fit in the inode itself (depth 0); more get leaves of `leaf_capacity` runs, and above
    /// them as many levels of index blocks as it takes until the top level fits in the inode
    /// (`ultar_ext4::extent_levels`, OFFEN-PLAN 3.14) – up to Linux's depth 5 and as many tree blocks
    /// as the reader walks ([`EXTENT_NODES_MAX`]: a tree it could not read back again is refused).
    /// Depth 1 alone ended at about 170 GiB (the 193-GiB file of the device report HW-8d7b36cb I3),
    /// depth 2 at 4 index blocks (1 KiB blocks: 28 224 extents). The tree blocks are written (with
    /// checksum) before returning.
    fn extent_tree(&self, ino: u64, raw: &[u8], runs: &[(u64, u64)]) -> WResult<([u8; 60], Vec<(u64, u64)>)> {
        let mut root = [0u8; 60];
        let per = self.leaf_capacity();
        let levels = ultar_ext4::extent_levels(runs.len(), per, 4, EXTENT_DEPTH_MAX as usize, EXTENT_NODES_MAX as usize).ok_or(crate::msg::EXT4_FRAGMENTED)?;
        if levels.is_empty() {
            Self::extent_node(&mut root, runs, 0, 4, 0);
            return Ok((root, Vec::new()));
        }
        let sb = self.sb().ok_or("Lesefehler")?;
        let total: usize = levels.iter().sum();
        let blocks: Vec<u64> = self.alloc_blocks(total as u64)?.iter().flat_map(|&(s, l)| s..s + l).collect();
        let taken: Vec<(u64, u64)> = blocks.iter().map(|&b| (b, 1)).collect();
        let mut free = blocks.iter().copied();
        // (block, first logical block) of each node of the level being written, leaves first
        let mut level = Vec::new();
        let mut logical = 0u64;
        for chunk in runs.chunks(per) {
            let leaf = free.next().ok_or(NO_SPACE)?;
            level.push((leaf, logical));
            let blk = self.tree_block(&sb, ino, raw, chunk, logical, 0);
            logical += chunk.iter().map(|r| r.1).sum::<u64>();
            if let Err(e) = self.put_block(leaf, &blk) {
                let _ = self.free_runs(&taken);
                return Err(e);
            }
        }
        for depth in 1..levels.len() as u64 {
            let mut upper = Vec::new();
            for chunk in level.chunks(per) {
                let node = free.next().ok_or(NO_SPACE)?;
                upper.push((node, chunk[0].1));
                if let Err(e) = self.put_block(node, &self.tree_block(&sb, ino, raw, chunk, 0, depth)) {
                    let _ = self.free_runs(&taken);
                    return Err(e);
                }
            }
            level = upper;
        }
        Self::index_node(&mut root, &level, 4, levels.len() as u64);
        Ok((root, taken))
    }

    /// Writes `data` into freshly allocated blocks; returns the runs.
    fn write_runs(&self, data: &[u8]) -> WResult<Vec<(u64, u64)>> {
        self.write_runs_mode(data, true)
    }

    /// [`Ext4::write_runs`]; `mark` false: the blocks are only reserved in memory (a large file
    /// being written, see [`Ext4::reserved`]).
    fn write_runs_mode(&self, data: &[u8], mark: bool) -> WResult<Vec<(u64, u64)>> {
        let nb = (data.len() as u64).div_ceil(self.bs);
        let runs = if nb > 0 { self.alloc_blocks_mode(nb, mark)? } else { Vec::new() };
        let mut logical = 0u64;
        for &(start, len) in &runs {
            let s = (logical * self.bs) as usize;
            let e = ((logical + len) * self.bs) as usize;
            let mut chunk = data[s.min(data.len())..e.min(data.len())].to_vec();
            chunk.resize((len * self.bs) as usize, 0);
            if let Err(e) = self.put_block_n(start, &chunk) {
                if mark {
                    let _ = self.free_runs(&runs);
                } else {
                    self.give_back(&runs);
                }
                return Err(e);
            }
            logical += len;
        }
        Ok(runs)
    }

    /// Data runs (in file order) and extent tree blocks of an extent inode; `None` for other inodes.
    fn data_and_tree(&self, raw: &[u8]) -> Option<(Vec<(u64, u64)>, Vec<(u64, u64)>)> {
        if le32(raw, 32) & 0x80000 == 0 {
            return None;
        }
        fn walk(fs: &Ext4, node: &[u8], data: &mut Vec<(u64, u64)>, tree: &mut Vec<(u64, u64)>, d: u64, budget: &mut u32) -> Option<()> {
            if !extent_node_ok(node, d) {
                return None;
            }
            for k in 0..le16(node, 2) as usize {
                let e = node.get(12 + k * 12..24 + k * 12)?;
                if d == 0 {
                    let len = le16(e, 4);
                    data.push((le32(e, 8) | le16(e, 6) << 32, if len > 32768 { len - 32768 } else { len }));
                } else {
                    let leaf = le32(e, 4) | le16(e, 8) << 32;
                    *budget = budget.checked_sub(1)?;
                    tree.push((leaf, 1));
                    walk(fs, &fs.read_blocks(leaf, 1)?, data, tree, d - 1, budget)?;
                }
            }
            Some(())
        }
        let (mut data, mut tree) = (Vec::new(), Vec::new());
        let mut budget = EXTENT_NODES_MAX;
        walk(self, &raw[40..100], &mut data, &mut tree, le16(raw, 46), &mut budget)?;
        Some((data, tree))
    }

    /// Like [`Ext4::set_data`] when the free space cannot hold a second copy of the file: the data goes
    /// into the file's own blocks (more are taken only for growth, the rest is freed). A stop while it
    /// writes leaves a mix of old and new bytes – the file system itself stays consistent (the inode
    /// changes last). Only used when the copy found no room (a file larger than the free space could
    /// otherwise never be changed again: `ENOSPC` on a half-empty disk).
    fn set_data_in_place(&self, ino: u64, raw: &mut [u8], data: &[u8]) -> WResult<()> {
        let Some((old, tree)) = self.data_and_tree(raw) else { return Err(NO_SPACE) };
        let need = (data.len() as u64).div_ceil(self.bs);
        let have: u64 = old.iter().map(|r| r.1).sum();
        // growth first: without room for it nothing has changed yet
        let extra = if need > have { self.alloc_blocks(need - have)? } else { Vec::new() };
        let (mut runs, mut tail) = (Vec::new(), Vec::new());
        let mut left = need;
        for &(start, len) in &old {
            let take = len.min(left);
            if take > 0 {
                runs.push((start, take));
            }
            if take < len {
                tail.push((start + take, len - take));
            }
            left -= take;
        }
        runs.extend_from_slice(&extra);
        let mut logical = 0u64;
        for &(start, len) in &runs {
            let s = ((logical * self.bs) as usize).min(data.len());
            let e = (((logical + len) * self.bs) as usize).min(data.len());
            let mut chunk = data[s..e].to_vec();
            chunk.resize((len * self.bs) as usize, 0);
            self.put_block_n(start, &chunk)?;
            logical += len;
        }
        let (root, leaves) = match self.extent_tree(ino, raw, &runs) {
            Ok(t) => t,
            Err(e) => {
                let _ = self.free_runs(&extra);
                return Err(e);
            }
        };
        raw[40..100].copy_from_slice(&root);
        // the index flag stays: an indexed directory keeps its index blocks byte for byte (3.15)
        let flags = le32(raw, 32) | 0x80000;
        put32(raw, 32, flags);
        put32(raw, 4, data.len() as u64);
        put32(raw, 108, (data.len() as u64) >> 32);
        let sectors = (need + leaves.len() as u64) * self.bs / 512;
        put32(raw, 0x1C, sectors);
        put16(raw, 0x74, sectors >> 32);
        let now = now_secs();
        put32(raw, 0x0C, now);
        put32(raw, 0x10, now);
        self.put_inode(ino, raw)?;
        tail.extend_from_slice(&tree);
        if !tail.is_empty() {
            self.free_runs(&tail)?;
        }
        Ok(())
    }

    /// Size of the file system for `statfs`: (block size, blocks, free blocks, free blocks for
    /// everyone – without the reserved ones –, inodes, free inodes).
    pub fn space(&self) -> Option<(u64, u64, u64, u64, u64, u64)> {
        let sb = self.sb()?;
        let wide = le32(&sb, 96) & 0x80 != 0;
        let hi = |o: usize| if wide { le32(&sb, o) << 32 } else { 0 };
        let blocks = le32(&sb, 4) | hi(0x150);
        let reserved = le32(&sb, 8) | hi(0x154);
        // blocks of unfinished large files are free on the disk but not to be had
        let free = (le32(&sb, 12) | hi(0x158)).saturating_sub(self.reserved_total());
        Some((self.bs, blocks, free, free.saturating_sub(reserved), le32(&sb, 0), le32(&sb, 16)))
    }

    /// Inhalt eines Inodes vollständig ersetzen. Order: data blocks, extent leaves, inode, then
    /// the old blocks are freed – a stop in between leaves the old content (and leaked blocks).
    /// Without room for that copy the file's own blocks are reused ([`Ext4::set_data_in_place`]).
    fn set_data(&self, ino: u64, data: &[u8]) -> WResult<()> {
        let mut raw = self.get_raw(ino)?;
        if le32(&raw, 32) & 0x1000_0000 != 0 {
            return Err(crate::msg::EXT4_INLINE);
        }
        let old = self.inode_blocks(&raw);
        let runs = match self.write_runs(data) {
            Ok(r) => r,
            Err(e) if e == NO_SPACE && !old.is_empty() => return self.set_data_in_place(ino, &mut raw, data),
            Err(e) => return Err(e),
        };
        let (root, leaves) = match self.extent_tree(ino, &raw, &runs) {
            Ok(t) => t,
            Err(e) => {
                let _ = self.free_runs(&runs);
                return Err(e);
            }
        };
        raw[40..100].copy_from_slice(&root);
        // the index flag stays: an indexed directory keeps its index blocks byte for byte (3.15)
        let flags = le32(&raw, 32) | 0x80000;
        put32(&mut raw, 32, flags);
        put32(&mut raw, 4, data.len() as u64);
        put32(&mut raw, 108, (data.len() as u64) >> 32);
        let nb = (data.len() as u64).div_ceil(self.bs) + leaves.len() as u64;
        let sectors = nb * self.bs / 512;
        put32(&mut raw, 0x1C, sectors);
        put16(&mut raw, 0x74, sectors >> 32);
        let now = now_secs();
        put32(&mut raw, 0x0C, now);
        put32(&mut raw, 0x10, now);
        self.put_inode(ino, &mut raw)?;
        if !old.is_empty() {
            self.free_runs(&old)?;
        }
        Ok(())
    }

    /// The file system's block size.
    pub fn block_size(&self) -> u64 {
        self.bs
    }

    fn put_block_n(&self, b: u64, data: &[u8]) -> WResult<()> {
        for (i, c) in data.chunks((1 << 20) as usize).enumerate() {
            let blk = b + (i as u64) * ((1 << 20) / self.bs);
            self.put_block(blk, c)?;
        }
        Ok(())
    }

    fn new_inode(&self, mode: u16, dir: bool) -> WResult<u64> {
        let ino = self.alloc_inode(dir)?;
        let mut raw = alloc::vec![0u8; self.isize as usize];
        put16(&mut raw, 0, mode as u64);
        let now = now_secs();
        for o in [8usize, 0x0C, 0x10] {
            put32(&mut raw, o, now);
        }
        put16(&mut raw, 0x1A, if dir { 2 } else { 1 });
        put32(&mut raw, 32, 0x80000);
        let mut ib = [0u8; 60];
        put16(&mut ib, 0, 0xF30A);
        put16(&mut ib, 4, 4);
        raw[40..100].copy_from_slice(&ib);
        put32(&mut raw, 0x64, crate::syscall::random_u64());
        if self.isize > 128 {
            put16(&mut raw, 0x80, 32);
            put32(&mut raw, 0x90, now);
        }
        self.put_inode(ino, &mut raw)?;
        Ok(ino)
    }

    /// Verzeichnisblöcke (logisch → physisch) eines Verzeichnisses: those inside its size; `None`
    /// when memory for the list is refused. The extents come from the disk – up to 1024 leaves of
    /// 32768-block extents named 10^10 blocks, a list no memory holds (a kernel stop); a valid
    /// directory has no block past its size.
    fn dir_blocks(&self, ino: &Inode) -> Option<Vec<u64>> {
        let mut ex = Vec::new();
        self.extents(&ino.block, &mut ex);
        let nblocks = ino.size.div_ceil(self.bs);
        let inside = |lb: u64, len: u64| len.min(nblocks.saturating_sub(lb));
        let total = ex.iter().fold(0u64, |t, e| t.saturating_add(inside(e.0, e.2)));
        let mut v = crate::mem::try_with_capacity(usize::try_from(total).ok()?)?;
        for (lb, p, len, _) in ex {
            v.extend((0..inside(lb, len)).map(|k| p + k));
        }
        Some(v)
    }

    fn dir_tail_csum(&self, sb: &[u8], dino: u64, draw: &[u8], blk: &mut [u8]) {
        if !self.csum(sb) {
            return;
        }
        let bs = self.bs as usize;
        let t = bs - 12;
        if le32(blk, t) != 0 || le16(blk, t + 4) != 12 || blk[t + 7] != 0xDE {
            return;
        }
        let c = crc32c(self.inode_seed(sb, dino, draw), &blk[..t]);
        put32(blk, t + 8, c as u64);
    }

    /// Eintrag in ein Verzeichnis einfügen
    /// Whether this writer can add an entry to the directory `dino` (extents; an HTree index is fine
    /// since OFFEN-PLAN 3.15, an encrypted directory is not) – asked before anything is allocated, so a
    /// refusal leaves no unattached inode or block behind.
    fn can_add(&self, dino: u64) -> WResult<()> {
        let dir = self.inode(dino).ok_or("Lesefehler")?;
        if dir.flags & 0x800 != 0 {
            return Err("verschlüsseltes Verzeichnis");
        }
        if dir.flags & 0x80000 == 0 {
            return Err("Verzeichnis ohne Extents");
        }
        Ok(())
    }

    fn dir_add(&self, dino: u64, name: &str, ino: u64, ftype: u8) -> WResult<()> {
        // the name length is one byte on the disk, and a new block must hold the entry
        if name.is_empty() || name.len() > 255 {
            return Err(BAD_NAME);
        }
        let sb = self.sb().ok_or("Lesefehler")?;
        let mut draw = self.get_raw(dino)?;
        self.can_add(dino)?;
        let mut dir = self.inode(dino).ok_or("Lesefehler")?;
        if dir.flags & 0x1000 != 0 {
            if self.htree_add(&sb, dino, &draw, &dir, name, ino, ftype)? {
                return Ok(());
            }
            // the index was taken away: the directory is a linear one now
            draw = self.get_raw(dino)?;
            dir = self.inode(dino).ok_or("Lesefehler")?;
        }
        let need = dirent::entry_len(name.len());
        let bs = self.bs as usize;
        let end = if self.csum(&sb) { bs - 12 } else { bs };
        for b in self.dir_blocks(&dir).ok_or(READ_FAILED)? {
            let mut blk = self.block(b)?;
            // records come from the disk: the slot lies inside the block (a record 12 bytes past a
            // block without checksum tail had the new entry written past it – a kernel stop, K-07)
            if let Some(s) = dirent::slot(&blk, end, need) {
                let (no, nrec) = s.new_entry();
                if s.used != 0 {
                    put16(&mut blk, s.at + 4, s.used as u64);
                }
                put32(&mut blk, no, ino);
                put16(&mut blk, no + 4, nrec as u64);
                blk[no + 6] = name.len() as u8;
                blk[no + 7] = ftype;
                blk[no + 8..no + 8 + name.len()].copy_from_slice(name.as_bytes());
                self.dir_tail_csum(&sb, dino, &draw, &mut blk);
                return self.put_block(b, &blk);
            }
        }
        // neuer Block für das Verzeichnis
        let mut data = self.read_res(&dir, 64 << 20).ok_or(READ_FAILED)?;
        let mut nb = alloc::vec![0u8; bs];
        put32(&mut nb, 0, ino);
        put16(&mut nb, 4, end as u64);
        nb[6] = name.len() as u8;
        nb[7] = ftype;
        nb[8..8 + name.len()].copy_from_slice(name.as_bytes());
        if self.csum(&sb) {
            put16(&mut nb, bs - 12 + 4, 12);
            nb[bs - 12 + 7] = 0xDE;
        }
        data.extend_from_slice(&nb);
        self.set_data(dino, &data)?;
        // Prüfsumme des neuen (letzten) Blocks
        let dir = self.inode(dino).ok_or("Lesefehler")?;
        let draw = self.get_raw(dino)?;
        if let Some(&last) = self.dir_blocks(&dir).ok_or(READ_FAILED)?.last() {
            let mut blk = self.block(last)?;
            self.dir_tail_csum(&sb, dino, &draw, &mut blk);
            self.put_block(last, &blk)?;
        }
        Ok(())
    }

    /// The checksum of an index block whose entries start at `off` (`dx_tail` after `limit`
    /// entries: crc32c over header and entries in use, the reserved word and a zero checksum).
    fn dx_csum(&self, sb: &[u8], dino: u64, draw: &[u8], blk: &mut [u8], off: usize) {
        if !self.csum(sb) {
            return;
        }
        let (limit, count) = (le16(blk, off) as usize, le16(blk, off + 2) as usize);
        let t = off + limit * 8;
        if count > limit || t + 8 > blk.len() {
            return;
        }
        let mut c = crc32c(self.inode_seed(sb, dino, draw), &blk[..off + count * 8]);
        c = crc32c(c, &blk[t..t + 4]);
        c = crc32c(c, &[0u8; 4]);
        put32(blk, t + 4, c as u64);
    }

    /// The checksum tail of a directory block made here (records end before it).
    fn with_tail(&self, sb: &[u8], dino: u64, draw: &[u8], mut blk: Vec<u8>) -> Vec<u8> {
        if self.csum(sb) {
            let t = blk.len() - 12;
            blk[t..].fill(0);
            put16(&mut blk, t + 4, 12);
            blk[t + 7] = 0xDE;
            self.dir_tail_csum(sb, dino, draw, &mut blk);
        }
        blk
    }

    /// Adds an entry to an indexed (HTree) directory (OFFEN-PLAN 3.15): the name's hash
    /// (`legacy`/`half_md4`/`tea` with the file system's seed) picks the leaf through the index as
    /// Linux does. A leaf with room takes the entry in place. A full leaf is split at a hash
    /// boundary near half its bytes: the upper part goes to a new block at the end of the directory,
    /// and the index block above gets an entry for it – all in one new copy of the directory
    /// ([`Ext4::set_data`]: blocks first, then the inode, then the old blocks are freed). Where that
    /// index block is full (Linux would add a level or split it), the index is case folded or its
    /// layout unknown, the directory loses its index instead ([`Ext4::unindex`]; Linux and e2fsck
    /// read it linearly, `e2fsck -D` indexes it again) and `Ok(false)` tells the caller to add the
    /// entry the linear way.
    #[allow(clippy::too_many_arguments)]
    fn htree_add(&self, sb: &[u8], dino: u64, draw: &[u8], dir: &Inode, name: &str, ino: u64, ftype: u8) -> WResult<bool> {
        let bs = self.bs as usize;
        let (end, tail) = if self.csum(sb) { (bs - 12, 8) } else { (bs, 0) };
        let blocks = self.dir_blocks(dir).ok_or(READ_FAILED)?;
        let first = *blocks.first().ok_or(READ_FAILED)?;
        let root = self.block(first)?;
        let unsigned = le32(sb, 0x160) & 2 != 0;
        let seed = [le32(sb, 0xEC) as u32, le32(sb, 0xF0) as u32, le32(sb, 0xF4) as u32, le32(sb, 0xF8) as u32];
        let hash_of = |version: u8, n: &[u8]| htree::name_hash(version, unsigned, seed, n);
        // case folding hashes the folded name: not done here
        let Some((version, levels, root_off)) = htree::root(&root).filter(|_| dir.flags & 0x4000_0000 == 0) else {
            self.unindex(sb, dino, draw, dir)?;
            return Ok(false);
        };
        let Some(hash) = hash_of(version, name.as_bytes()) else {
            self.unindex(sb, dino, draw, dir)?;
            return Ok(false);
        };
        // down the index: (logical block, block, entries' offset, index of the entry taken) per level
        let mut path: Vec<(u32, Vec<u8>, usize, usize)> = Vec::new();
        let (mut lblk, mut blk, mut off) = (0u32, root, root_off);
        let leaf_l = loop {
            let found = htree::counts(&blk, off, tail).and_then(|(_, count)| {
                let i = htree::find(&blk, off, count, hash)?;
                Some((i, htree::entry(&blk, off, i)?.1))
            });
            let Some((i, child)) = found.filter(|&(_, c)| (c as usize) < blocks.len()) else {
                self.unindex(sb, dino, draw, dir)?;
                return Ok(false);
            };
            path.push((lblk, blk, off, i));
            if path.len() > levels as usize {
                break child;
            }
            let node = self.block(blocks[child as usize])?;
            if !htree::is_node(&node) {
                self.unindex(sb, dino, draw, dir)?;
                return Ok(false);
            }
            (lblk, blk, off) = (child, node, 8);
        };
        let leaf_p = blocks[leaf_l as usize];
        let mut leaf = self.block(leaf_p)?;
        if let Some(s) = dirent::slot(&leaf, end, dirent::entry_len(name.len())) {
            let (no, nrec) = s.new_entry();
            if s.used != 0 {
                put16(&mut leaf, s.at + 4, s.used as u64);
            }
            put32(&mut leaf, no, ino);
            put16(&mut leaf, no + 4, nrec as u64);
            leaf[no + 6] = name.len() as u8;
            leaf[no + 7] = ftype;
            leaf[no + 8..no + 8 + name.len()].copy_from_slice(name.as_bytes());
            self.dir_tail_csum(sb, dino, draw, &mut leaf);
            self.put_block(leaf_p, &leaf)?;
            return Ok(true);
        }
        // the leaf is full: split it at a hash boundary, the upper part into a new block
        let mut items = htree::live(&leaf, end).unwrap_or_default();
        items.push((ino as u32, ftype, Vec::from(name.as_bytes())));
        let mut sorted = Vec::with_capacity(items.len());
        for (k, it) in items.iter().enumerate() {
            match hash_of(version, &it.2) {
                Some(h) => sorted.push((h, dirent::entry_len(it.2.len()), k)),
                None => break,
            }
        }
        sorted.sort_unstable();
        let pairs: Vec<(u32, usize)> = sorted.iter().map(|e| (e.0, e.1)).collect();
        let split = (sorted.len() == items.len()).then(|| htree::split_at(&pairs)).flatten();
        let packed = split.and_then(|k| {
            let part = |r: &[(u32, usize, usize)]| r.iter().map(|e| (items[e.2].0, items[e.2].1, items[e.2].2.as_slice())).collect::<Vec<_>>();
            Some((sorted[k].0, htree::pack(&part(&sorted[..k]), end, bs)?, htree::pack(&part(&sorted[k..]), end, bs)?))
        });
        let mut data = self.read_res(dir, 64 << 20).ok_or(READ_FAILED)?;
        if data.len() != blocks.len() * bs {
            return Err(READ_FAILED);
        }
        let path: Vec<(u32, usize, usize)> = path.into_iter().map(|(l, _, off, i)| (l, off, i)).collect();
        let done = packed.and_then(|(split_hash, lower, upper)| {
            let new_leaf = (data.len() / bs) as u32;
            data[leaf_l as usize * bs..][..bs].copy_from_slice(&self.with_tail(sb, dino, draw, lower));
            data.extend_from_slice(&self.with_tail(sb, dino, draw, upper));
            Self::dx_insert(&mut data, bs, tail, &path, path.len() - 1, split_hash, new_leaf)
        });
        if done.is_none() {
            self.unindex(sb, dino, draw, dir)?;
            return Ok(false);
        }
        // checksums of every index block (cheap, and a moved entry changes more than one)
        for l in 0..data.len() / bs {
            let blk = &mut data[l * bs..][..bs];
            let off = if l == 0 { htree::root(blk).map(|r| r.2) } else { htree::is_node(blk).then_some(8) };
            if let Some(off) = off {
                self.dx_csum(sb, dino, draw, blk, off);
            }
        }
        self.set_data(dino, &data)?;
        Ok(true)
    }

    /// Puts the index entry `(hash, block)` after entry `path[depth].2` of the index block
    /// `path[depth]` (logical block, entries' offset, entry taken) in the directory's bytes `data`.
    /// A full index block below the root is split, its upper half going to a new block at the end
    /// (an entry for that in the level above); a full root gets a level below it (all its entries
    /// move to a new index block, the root keeps one entry for it) – as Linux, up to the two
    /// levels a directory without `largedir` has. `None` beyond that.
    fn dx_insert(data: &mut Vec<u8>, bs: usize, tail: usize, path: &[(u32, usize, usize)], depth: usize, hash: u32, block: u32) -> Option<()> {
        let (lblk, off, at) = path[depth];
        let range = lblk as usize * bs..(lblk as usize + 1) * bs;
        let (limit, count) = htree::counts(&data[range.clone()], off, tail)?;
        if count < limit {
            return htree::insert(&mut data[range], off, at, hash, block);
        }
        let list = htree::entries(&data[range.clone()], off, tail)?;
        let new_l = (data.len() / bs) as u32;
        if depth == 0 {
            // the root is full: a level below it, unless it has one already
            if data[30] != 0 {
                return None;
            }
            let mut node = htree::node(bs, tail, &list)?;
            htree::insert(&mut node, 8, at, hash, block)?;
            data.extend_from_slice(&node);
            data[30] = 1;
            return htree::set_entries(&mut data[range], off, &[(0, new_l)]);
        }
        // an index block below the root: split in halves, an entry for the upper one above
        let half = count / 2;
        let mut upper = htree::node(bs, tail, &list[half..])?;
        let mut lower = data[range.clone()].to_vec();
        htree::set_entries(&mut lower, off, &list[..half])?;
        if at >= half {
            htree::insert(&mut upper, 8, at - half, hash, block)?;
        } else {
            htree::insert(&mut lower, off, at, hash, block)?;
        }
        data[range].copy_from_slice(&lower);
        data.extend_from_slice(&upper);
        Self::dx_insert(data, bs, tail, path, depth - 1, list[half].0, new_l)
    }

    /// Takes the index of directory `dino` away (OFFEN-PLAN 3.15): the root keeps `.` and `..` with
    /// `..` reaching to the end of its records, every index block becomes an empty directory block
    /// (each with its checksum tail), then the inode loses the index flag. Linux and e2fsck read
    /// such a directory linearly (Linux also when a stop came between: an index it cannot use is
    /// searched linearly).
    fn unindex(&self, sb: &[u8], dino: u64, draw: &[u8], dir: &Inode) -> WResult<()> {
        let bs = self.bs as usize;
        let end = if self.csum(sb) { bs - 12 } else { bs };
        let blocks = self.dir_blocks(dir).ok_or(READ_FAILED)?;
        let first = *blocks.first().ok_or(READ_FAILED)?;
        let mut root = self.block(first)?;
        let dotdot = le16(&root, 16) as usize;
        if le16(&root, 4) != 12 || root[18] != 2 || &root[20..22] != b".." || dotdot + 12 != bs {
            return Err("Verzeichnis mit HTree-Index");
        }
        put16(&mut root, 16, (end - 12) as u64);
        root[24..].fill(0);
        let root = self.with_tail(sb, dino, draw, root);
        self.put_block(first, &root)?;
        let empty = htree::pack(&[], end, bs).ok_or(READ_FAILED)?;
        for &b in &blocks[1..] {
            if htree::is_node(&self.block(b)?) {
                self.put_block(b, &self.with_tail(sb, dino, draw, empty.clone()))?;
            }
        }
        let mut raw = self.get_raw(dino)?;
        let flags = le32(&raw, 32) & !0x1000;
        put32(&mut raw, 32, flags);
        self.put_inode(dino, &mut raw)
    }

    /// Eintrag entfernen; liefert die Inode-Nummer
    fn dir_remove(&self, dino: u64, name: &str) -> WResult<u64> {
        let sb = self.sb().ok_or("Lesefehler")?;
        let draw = self.get_raw(dino)?;
        let dir = self.inode(dino).ok_or("Lesefehler")?;
        // an indexed directory too: a name goes from its leaf, the hash ranges of the index stay right
        // (index blocks hold no name: their records are empty or `.`/`..`)
        let bs = self.bs as usize;
        let end = if self.csum(&sb) { bs - 12 } else { bs };
        for b in self.dir_blocks(&dir).ok_or(READ_FAILED)? {
            let mut blk = self.block(b)?;
            // a name length from the disk that reaches past the block does not match (it was a
            // slice past the block – a kernel stop, K-07)
            if let Some(f) = dirent::find(&blk, end, name.as_bytes()) {
                match f.prev {
                    Some(p) => {
                        let pr = le16(&blk, p + 4) as usize;
                        put16(&mut blk, p + 4, (pr + f.rec) as u64);
                    }
                    None => put32(&mut blk, f.at, 0),
                }
                self.dir_tail_csum(&sb, dino, &draw, &mut blk);
                self.put_block(b, &blk)?;
                return Ok(u64::from(f.ino));
            }
        }
        Err("nicht gefunden")
    }

    fn split(path: &str) -> (&str, &str) {
        let p = path.trim_end_matches('/');
        match p.rfind('/') {
            Some(i) => (&p[..i], &p[i + 1..]),
            None => ("", p),
        }
    }

    /// Datei anlegen oder ersetzen
    pub fn write_file(&self, path: &str, data: &[u8]) -> WResult<()> {
        let (parent, name) = Self::split(path);
        if name.is_empty() || name.len() > 255 {
            return Err(BAD_NAME);
        }
        let (dino, d) = self.lookup(parent).ok_or(NO_DIR)?;
        if !d.is_dir() {
            return Err(NOT_DIR);
        }
        let existing = self.entries(&d).ok_or(READ_FAILED)?.into_iter().find(|e| e.0 == name).map(|e| e.1);
        let ino = match existing {
            Some(i) => {
                if self.inode(i).map(|n| n.is_dir()).unwrap_or(false) {
                    return Err("ist ein Verzeichnis");
                }
                i
            }
            None => {
                self.can_add(dino)?;
                let i = self.new_inode(0o100644, false)?;
                if let Err(e) = self.dir_add(dino, name, i, 1) {
                    let _ = crate::heap::undo(|| self.free_inode(i, false));
                    return Err(e);
                }
                i
            }
        };
        self.set_data(ino, data)
    }

    /// Symbolic link at `path` to `target` (stored as is, not checked): a fast link (target in
    /// i_block, no block) below 60 bytes, else one data block like a file's.
    pub fn symlink(&self, path: &str, target: &str) -> WResult<()> {
        let (parent, name) = Self::split(path);
        if name.is_empty() || name.len() > 255 || target.is_empty() || target.len() >= self.bs as usize {
            return Err(BAD_NAME);
        }
        let (dino, d) = self.lookup(parent).ok_or(NO_DIR)?;
        if !d.is_dir() {
            return Err(NOT_DIR);
        }
        if self.entries(&d).ok_or(READ_FAILED)?.iter().any(|e| e.0 == name) {
            return Err("existiert");
        }
        self.can_add(dino)?;
        let ino = self.new_inode(0o120777, false)?;
        let made = if target.len() < 60 {
            self.get_raw(ino).and_then(|mut raw| {
                raw[40..100].fill(0);
                raw[40..40 + target.len()].copy_from_slice(target.as_bytes());
                let flags = le32(&raw, 32) & !0x80000;
                put32(&mut raw, 32, flags);
                put32(&mut raw, 4, target.len() as u64);
                put32(&mut raw, 108, 0);
                put32(&mut raw, 0x1C, 0);
                self.put_inode(ino, &mut raw)
            })
        } else {
            self.set_data(ino, target.as_bytes())
        };
        if let Err(e) = made.and_then(|()| self.dir_add(dino, name, ino, 7)) {
            let _ = crate::heap::undo(|| self.free_inode(ino, false));
            return Err(e);
        }
        Ok(())
    }

    pub fn mkdir(&self, path: &str) -> WResult<()> {
        let (parent, name) = Self::split(path);
        // checked before the inode is taken (a name of 4089 bytes and more was copied past the new
        // directory block – a kernel stop; 256 and more wrote a wrong name length, K-07)
        if name.is_empty() || name.len() > 255 {
            return Err(BAD_NAME);
        }
        let (dino, d) = self.lookup(parent).ok_or(NO_DIR)?;
        if self.entries(&d).ok_or(READ_FAILED)?.iter().any(|e| e.0 == name) {
            return Err("existiert");
        }
        self.can_add(dino)?;
        let ino = self.new_inode(0o040755, true)?;
        // every step after taking the inode: a failure (an I/O error, refused memory) gives back what was
        // taken – an early return here left an inode taken that no directory names (e2fsck: unattached)
        let made = (|| -> WResult<()> {
            let sb = self.sb().ok_or("Lesefehler")?;
            let bs = self.bs as usize;
            let mut blk = alloc::vec![0u8; bs];
            put32(&mut blk, 0, ino);
            put16(&mut blk, 4, 12);
            blk[6] = 1;
            blk[7] = 2;
            blk[8] = b'.';
            put32(&mut blk, 12, dino);
            let end = if self.csum(&sb) { bs - 12 } else { bs };
            put16(&mut blk, 16, (end - 12) as u64);
            blk[18] = 2;
            blk[19] = 2;
            blk[20] = b'.';
            blk[21] = b'.';
            if self.csum(&sb) {
                put16(&mut blk, bs - 12 + 4, 12);
                blk[bs - 12 + 7] = 0xDE;
            }
            self.set_data(ino, &blk)?;
            let raw = self.get_raw(ino)?;
            let dir = self.inode(ino).ok_or("Lesefehler")?;
            if let Some(&b0) = self.dir_blocks(&dir).ok_or(READ_FAILED)?.first() {
                let mut b = self.block(b0)?;
                self.dir_tail_csum(&sb, ino, &raw, &mut b);
                self.put_block(b0, &b)?;
            }
            self.dir_add(dino, name, ino, 2)
        })();
        if let Err(e) = made {
            // nothing of the new directory stays allocated (the undo itself is never refused memory)
            crate::heap::undo(|| {
                if let Ok(raw) = self.get_raw(ino) {
                    let _ = self.free_runs(&self.inode_blocks(&raw));
                }
                let _ = self.free_inode(ino, true);
            });
            return Err(e);
        }
        let mut praw = self.get_raw(dino)?;
        let links = le16(&praw, 0x1A) + 1;
        put16(&mut praw, 0x1A, links);
        self.put_inode(dino, &mut praw)
    }

    pub fn unlink(&self, path: &str) -> WResult<()> {
        let (parent, name) = Self::split(path);
        let (dino, dnode) = self.lookup(parent).ok_or(NO_DIR)?;
        // the entry itself, never what a link at the name points to (a link is removed as a link,
        // also when its target is a directory or missing)
        let ino = self.list(&dnode).into_iter().find(|e| e.0 == name).map(|e| e.1).ok_or("nicht gefunden")?;
        let node = self.inode(ino).ok_or("Lesefehler")?;
        let dir = node.is_dir();
        if dir && !self.entries(&node).ok_or(READ_FAILED)?.is_empty() {
            return Err("Verzeichnis nicht leer");
        }
        let _ = ino;
        let ino = self.dir_remove(dino, name)?;
        // the entry is gone: the rest must be done, never stopped half way for want of memory (an inode
        // no directory names, its blocks and its bit still taken)
        crate::heap::undo(|| self.release(ino, dino, dir))
    }

    /// The second half of [`Ext4::unlink`]: the link count of `ino` (its blocks and the inode freed at
    /// zero) and, for a directory, its parent's.
    fn release(&self, ino: u64, dino: u64, dir: bool) -> WResult<()> {
        let mut raw = self.get_raw(ino)?;
        let links = le16(&raw, 0x1A).saturating_sub(if dir { 2 } else { 1 });
        put16(&mut raw, 0x1A, links);
        if links == 0 {
            let blocks = self.inode_blocks(&raw);
            put32(&mut raw, 0x14, now_secs());
            put32(&mut raw, 4, 0);
            self.put_inode(ino, &mut raw)?;
            self.free_runs(&blocks)?;
            self.free_inode(ino, dir)?;
        } else {
            self.put_inode(ino, &mut raw)?;
        }
        if dir {
            let mut praw = self.get_raw(dino)?;
            let l = le16(&praw, 0x1A).saturating_sub(1);
            put16(&mut praw, 0x1A, l);
            self.put_inode(dino, &mut praw)?;
        }
        Ok(())
    }

    /// Moves the directory at `old` (with everything in it) to the free name `new` on this file
    /// system: its entry goes from one parent to the other, its `..` names the new parent and the
    /// parents' link counts follow (the inode, its contents and attributes stay as they are).
    pub fn rename_dir(&self, old: &str, new: &str) -> WResult<()> {
        let ((op, oname), (np, nname)) = (Self::split(old), Self::split(new));
        if nname.is_empty() || nname.len() > 255 {
            return Err(NO_DIR);
        }
        let (odino, onode) = self.lookup(op).ok_or(NO_DIR)?;
        let (ndino, nnode) = self.lookup(np).ok_or(NO_DIR)?;
        if !nnode.is_dir() {
            return Err(NOT_DIR);
        }
        let ino = self.list(&onode).into_iter().find(|e| e.0 == oname).map(|e| e.1).ok_or("nicht gefunden")?;
        if !self.inode(ino).ok_or("Lesefehler")?.is_dir() {
            return Err(NOT_DIR);
        }
        if self.entries(&nnode).ok_or(READ_FAILED)?.iter().any(|e| e.0 == nname) {
            return Err("existiert");
        }
        self.can_add(ndino)?;
        self.dir_add(ndino, nname, ino, 2)?;
        if let Err(e) = self.dir_remove(odino, oname) {
            // the new entry goes again: the directory keeps its one name
            let _ = crate::heap::undo(|| self.dir_remove(ndino, nname));
            return Err(e);
        }
        if odino != ndino {
            self.set_dotdot(ino, ndino)?;
            for (dino, step) in [(odino, -1i64), (ndino, 1)] {
                let mut raw = self.get_raw(dino)?;
                let links = (le16(&raw, 0x1A) as i64 + step).max(1) as u64;
                put16(&mut raw, 0x1A, links);
                self.put_inode(dino, &mut raw)?;
            }
        }
        Ok(())
    }

    /// A hard link: `new` (a free name) names the regular file at `old` too; its link count grows.
    pub fn link(&self, old: &str, new: &str) -> WResult<()> {
        let (np, nname) = Self::split(new);
        if nname.is_empty() || nname.len() > 255 {
            return Err(NO_DIR);
        }
        let (ino, node) = self.lookup(old).ok_or("nicht gefunden")?;
        if node.is_dir() || node.is_link() {
            return Err(NOT_DIR);
        }
        let (ndino, nnode) = self.lookup(np).ok_or(NO_DIR)?;
        if !nnode.is_dir() {
            return Err(NOT_DIR);
        }
        if self.entries(&nnode).ok_or(READ_FAILED)?.iter().any(|e| e.0 == nname) {
            return Err("existiert");
        }
        self.can_add(ndino)?;
        self.dir_add(ndino, nname, ino, 1)?;
        let mut raw = self.get_raw(ino)?;
        let links = le16(&raw, 0x1A) + 1;
        put16(&mut raw, 0x1A, links);
        self.put_inode(ino, &mut raw)
    }

    /// Inode number and link count of the entry at `path`.
    pub fn ino_links(&self, path: &str) -> Option<(u64, u64)> {
        let (ino, _) = self.lookup(path)?;
        let raw = self.get_raw(ino).ok()?;
        Some((ino, le16(&raw, 0x1A)))
    }

    /// Points the `..` entry of directory `ino` (the second entry of its first block) at `parent`.
    fn set_dotdot(&self, ino: u64, parent: u64) -> WResult<()> {
        let sb = self.sb().ok_or("Lesefehler")?;
        let raw = self.get_raw(ino)?;
        let dir = self.inode(ino).ok_or("Lesefehler")?;
        let b0 = *self.dir_blocks(&dir).ok_or(READ_FAILED)?.first().ok_or("Lesefehler")?;
        let mut blk = self.block(b0)?;
        let second = le16(&blk, 4) as usize;
        if second < 12 || second + 10 > blk.len() || blk[second + 6] != 2 || &blk[second + 8..second + 10] != b".." {
            return Err("Verzeichnis ohne ..");
        }
        put32(&mut blk, second, parent);
        self.dir_tail_csum(&sb, ino, &raw, &mut blk);
        // the root of an indexed directory: its index checksum covers `..` (it went stale before 3.15)
        if dir.flags & 0x1000 != 0 {
            if let Some((_, _, off)) = htree::root(&blk) {
                self.dx_csum(&sb, ino, &raw, &mut blk, off);
            }
        }
        self.put_block(b0, &blk)
    }

    /// Set permission bits (the file type is kept), owner and group of the inode at `path`, and its
    /// change time. Written through like every change of this driver.
    pub fn set_attr(&self, path: &str, perm: u16, uid: u32, gid: u32) -> WResult<()> {
        let (ino, _) = self.lookup(path).ok_or("not found")?;
        let mut raw = self.get_raw(ino)?;
        let kind = le16(&raw, 0) & 0xF000;
        put16(&mut raw, 0, kind | (perm as u64 & 0o7777));
        put16(&mut raw, 2, uid as u64 & 0xffff);
        put16(&mut raw, 0x78, uid as u64 >> 16);
        put16(&mut raw, 24, gid as u64 & 0xffff);
        put16(&mut raw, 0x7A, gid as u64 >> 16);
        put32(&mut raw, 0x0C, now_secs());
        self.put_inode(ino, &mut raw)
    }

    /// Schreiben möglich? (Prüfsummen-Art bekannt, kein offenes Journal)
    pub fn writable(&self) -> bool {
        let Some(sb) = self.sb() else { return false };
        let ro = le32(&sb, 100);
        let incompat = le32(&sb, 96);
        // gdt_csum ohne metadata_csum (crc16) und Journal mit offener Wiederherstellung: nicht schreiben
        !(ro & 0x10 != 0 && ro & 0x400 == 0) && incompat & 0x4 == 0
    }
}

fn now_secs() -> u64 {
    crate::syscall::epoch_secs()
}
