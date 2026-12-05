//! Hash tree in dm-verity format 1: every 4 KiB data block is hashed as SHA-256(salt ‖ block);
//! 128 digests fill one hash block (the rest of the block is zero); the hash blocks are hashed the
//! same way level by level until one block remains; its hash is the root hash. The levels are
//! stored top level first (as `veritysetup format --no-superblock` writes them).

use crate::digest;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

/// Size of a data and of a hash block in bytes.
pub const BLOCK: usize = 4096;
/// Size of a digest in bytes.
pub const DIGEST: usize = 32;
/// Digests per hash block.
pub const FANOUT: u64 = (BLOCK / DIGEST) as u64;
const BITS: u32 = 7;
/// Most levels (128^8 blocks are far beyond any partition).
pub const MAX_LEVELS: usize = 8;
/// Longest salt in bytes.
pub const MAX_SALT: usize = 64;

/// Sizes and places of the levels for a number of data blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    data_blocks: u64,
    levels: usize,
    count: [u64; MAX_LEVELS],
    start: [u64; MAX_LEVELS],
}

impl Geometry {
    /// The tree over `data_blocks` blocks. `None` below two blocks (dm-verity has no hash level
    /// then) or when the tree would need more than [`MAX_LEVELS`] levels.
    pub fn new(data_blocks: u64) -> Option<Self> {
        if data_blocks < 2 {
            return None;
        }
        let mut count = [0u64; MAX_LEVELS];
        let mut levels = 0;
        let mut n = data_blocks;
        loop {
            if levels == MAX_LEVELS {
                return None;
            }
            n = n.div_ceil(FANOUT);
            count[levels] = n;
            levels += 1;
            if n == 1 {
                break;
            }
        }
        let mut start = [0u64; MAX_LEVELS];
        let mut at = 0u64;
        for l in (0..levels).rev() {
            start[l] = at;
            at += count[l];
        }
        Some(Self {
            data_blocks,
            levels,
            count,
            start,
        })
    }

    /// Number of data blocks.
    pub fn data_blocks(&self) -> u64 {
        self.data_blocks
    }

    /// Number of hash levels.
    pub fn levels(&self) -> usize {
        self.levels
    }

    /// Hash blocks in all levels.
    pub fn hash_blocks(&self) -> u64 {
        self.count[..self.levels].iter().sum()
    }

    /// Size of the stored tree in bytes.
    pub fn tree_bytes(&self) -> u64 {
        self.hash_blocks() * BLOCK as u64
    }

    /// Place (in hash blocks from the start of the tree) of hash block `index` of `level`.
    pub fn position(&self, level: usize, index: u64) -> u64 {
        self.start[level] + index
    }
}

/// Builds the tree: `read(b, buf)` fills data block `b`. Returns the stored tree and the root hash.
pub fn build<E>(
    geo: &Geometry,
    salt: &[u8],
    mut read: impl FnMut(u64, &mut [u8]) -> Result<(), E>,
) -> Result<(Vec<u8>, [u8; 32]), E> {
    let mut tree = vec![0u8; geo.tree_bytes() as usize];
    let mut buf = vec![0u8; BLOCK];
    let put = |tree: &mut [u8], level: usize, child: u64, d: &[u8; 32]| {
        let at = geo.position(level, child >> BITS) as usize * BLOCK
            + (child % FANOUT) as usize * DIGEST;
        tree[at..at + DIGEST].copy_from_slice(d);
    };
    for b in 0..geo.data_blocks {
        read(b, &mut buf)?;
        let d = digest(salt, &buf);
        put(&mut tree, 0, b, &d);
    }
    for level in 1..geo.levels {
        for i in 0..geo.count[level - 1] {
            let at = geo.position(level - 1, i) as usize * BLOCK;
            let d = digest(salt, &tree[at..at + BLOCK]);
            put(&mut tree, level, i, &d);
        }
    }
    let top = geo.position(geo.levels - 1, 0) as usize * BLOCK;
    let root = digest(salt, &tree[top..top + BLOCK]);
    Ok((tree, root))
}

/// Why a block was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// The block lies beyond the protected data.
    OutOfRange,
    /// A hash block could not be read.
    HashRead,
    /// A hash block does not match its parent (level, 0 = right above the data).
    HashBlock(usize),
    /// The data block does not match its digest.
    Data,
}

/// Counters for `/proc/ultar/verity` and the measurements.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Data blocks checked and accepted.
    pub blocks: u64,
    /// Hash blocks read from the device (and proved).
    pub hash_reads: u64,
    /// Lookups of a hash block answered by the cache.
    pub cache_hits: u64,
    /// Blocks refused (data or hash).
    pub failures: u64,
}

/// Checks data blocks against a root hash, reading hash blocks only when they are needed and
/// keeping up to `cache_blocks` proved hash blocks (the least recently used goes first). A hash block is only
/// cached after it was proved against its parent, so the cache never holds an unproved block.
#[derive(Debug)]
pub struct Verifier {
    geo: Geometry,
    salt: Vec<u8>,
    root: [u8; 32],
    /// proved hash blocks by place, with the time of their last use
    cache: BTreeMap<u64, (Box<[u8; BLOCK]>, u64)>,
    clock: u64,
    cache_blocks: usize,
    stats: Stats,
}

impl Verifier {
    /// A verifier for the tree of `geo` with `salt` and `root`.
    pub fn new(geo: Geometry, salt: &[u8], root: [u8; 32], cache_blocks: usize) -> Self {
        Self {
            geo,
            salt: salt.to_vec(),
            root,
            cache: BTreeMap::new(),
            clock: 0,
            cache_blocks: cache_blocks.max(geo.levels),
            stats: Stats::default(),
        }
    }

    /// The geometry.
    pub fn geometry(&self) -> &Geometry {
        &self.geo
    }

    /// The counters so far.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    fn remember(&mut self, pos: u64, block: Box<[u8; BLOCK]>) {
        if self.cache.len() >= self.cache_blocks {
            // a new block is needed once per 128 data blocks at most: scanning for the oldest is cheap
            if let Some(old) = self.cache.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| *k) {
                self.cache.remove(&old);
            }
        }
        self.clock += 1;
        self.cache.insert(pos, (block, self.clock));
    }

    /// A proved hash block, marked as used now.
    fn cached(&mut self, pos: u64) -> Option<&[u8; BLOCK]> {
        self.clock += 1;
        let now = self.clock;
        self.cache.get_mut(&pos).map(|e| {
            e.1 = now;
            &*e.0
        })
    }

    /// Checks data block `block` (`data`, exactly [`BLOCK`] bytes). `read(pos, buf)` reads hash
    /// block `pos` (counted from the start of the tree) and returns `false` on an error.
    pub fn verify(
        &mut self,
        block: u64,
        data: &[u8],
        read: &mut dyn FnMut(u64, &mut [u8]) -> bool,
    ) -> Result<(), VerifyError> {
        let r = self.verify_inner(block, data, read);
        match r {
            Ok(()) => self.stats.blocks += 1,
            Err(_) => self.stats.failures += 1,
        }
        r
    }

    fn verify_inner(
        &mut self,
        block: u64,
        data: &[u8],
        read: &mut dyn FnMut(u64, &mut [u8]) -> bool,
    ) -> Result<(), VerifyError> {
        if block >= self.geo.data_blocks || data.len() != BLOCK {
            return Err(VerifyError::OutOfRange);
        }
        let top = self.geo.levels;
        // the hash block of `level` on the path of `block`, and where in it the digest of the
        // path's block one level below (of the data block itself at level 0) lies
        let node = |level: usize| block >> (BITS * (level as u32 + 1));
        let slot = |level: usize| ((block >> (BITS * level as u32)) % FANOUT) as usize * DIGEST;
        // the lowest level whose block is already proved
        let mut proved = 0;
        while proved < top
            && !self
                .cache
                .contains_key(&self.geo.position(proved, node(proved)))
        {
            proved += 1;
        }
        if proved < top {
            self.stats.cache_hits += 1;
        }
        // digest of the block of level `proved - 1` (or of the top block: the root)
        let mut expected = if proved == top {
            self.root
        } else {
            let pos = self.geo.position(proved, node(proved));
            let b = self.cached(pos).ok_or(VerifyError::HashRead)?;
            let mut e = [0u8; DIGEST];
            e.copy_from_slice(&b[slot(proved)..][..DIGEST]);
            e
        };
        for level in (0..proved).rev() {
            let pos = self.geo.position(level, node(level));
            let mut buf: Box<[u8; BLOCK]> = Box::new([0u8; BLOCK]);
            if !read(pos, &mut buf[..]) {
                return Err(VerifyError::HashRead);
            }
            self.stats.hash_reads += 1;
            if digest(&self.salt, &buf[..]) != expected {
                return Err(VerifyError::HashBlock(level));
            }
            if level > 0 {
                expected.copy_from_slice(&buf[slot(level)..][..DIGEST]);
            }
            self.remember(pos, buf);
        }
        let pos = self.geo.position(0, node(0));
        let d = digest(&self.salt, data);
        let leaf = self.cached(pos).ok_or(VerifyError::HashRead)?;
        let at = slot(0);
        if d[..] != leaf[at..at + DIGEST] {
            return Err(VerifyError::Data);
        }
        Ok(())
    }
}
