//! Memory the NPU reads and writes: page tables, the MMU's queues, firmware, IPC buffers, job
//! queues. The kernel hands out physical pages; the NPU reaches them through its own MMU.
//!
//! The NPU's accesses do not snoop the processor's caches (the driver turns snooping off, as the
//! Linux driver does), so an implementation must write CPU stores back before the NPU reads
//! ([`Mem::write`]) and drop stale lines before the CPU reads what the NPU wrote ([`Mem::read`]).

/// Size of one page, on both sides of the MMU.
pub const PAGE: u64 = 4096;

/// Physical memory for the NPU.
pub trait Mem {
    /// `pages` contiguous zeroed pages; their physical address, or `None` when there are none.
    fn alloc(&mut self, pages: usize) -> Option<u64>;
    /// Gives pages from [`Mem::alloc`] back.
    fn free(&mut self, phys: u64, pages: usize);
    /// Stores `data` at `phys` and makes it visible to the device.
    fn write(&mut self, phys: u64, data: &[u8]);
    /// Loads `out.len()` bytes at `phys` as the device wrote them.
    fn read(&mut self, phys: u64, out: &mut [u8]);

    /// A little-endian `u32`.
    fn write_u32(&mut self, phys: u64, v: u32) {
        self.write(phys, &v.to_le_bytes());
    }

    /// A little-endian `u64`.
    fn write_u64(&mut self, phys: u64, v: u64) {
        self.write(phys, &v.to_le_bytes());
    }

    /// A little-endian `u32`.
    fn read_u32(&mut self, phys: u64) -> u32 {
        let mut b = [0u8; 4];
        self.read(phys, &mut b);
        u32::from_le_bytes(b)
    }

    /// A little-endian `u64`.
    fn read_u64(&mut self, phys: u64) -> u64 {
        let mut b = [0u8; 8];
        self.read(phys, &mut b);
        u64::from_le_bytes(b)
    }

    /// Zeroes `len` bytes at `phys`.
    fn zero(&mut self, phys: u64, len: u64) {
        let z = [0u8; 512];
        let mut done = 0;
        while done < len {
            let n = (len - done).min(z.len() as u64) as usize;
            self.write(phys + done, &z[..n]);
            done += n as u64;
        }
    }
}

/// Little-endian field writer for a block that is built in memory first (boot parameters, IPC
/// and JSM messages, job queue entries, command buffers).
pub struct Block<const N: usize>(pub [u8; N]);

impl<const N: usize> Block<N> {
    /// All zero.
    pub fn new() -> Self {
        Block([0; N])
    }

    /// `v` at byte `off`.
    pub fn u8(&mut self, off: usize, v: u8) {
        self.0[off] = v;
    }

    /// `v` at byte `off`.
    pub fn u16(&mut self, off: usize, v: u16) {
        self.0[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    /// `v` at byte `off`.
    pub fn u32(&mut self, off: usize, v: u32) {
        self.0[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// `v` at byte `off`.
    pub fn u64(&mut self, off: usize, v: u64) {
        self.0[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }
}

impl<const N: usize> Default for Block<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Little-endian field reader for a block read from memory.
pub fn get_u32(b: &[u8], off: usize) -> u32 {
    b.get(off..off + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Little-endian field reader for a block read from memory.
pub fn get_u64(b: &[u8], off: usize) -> u64 {
    get_u32(b, off) as u64 | (get_u32(b, off + 4) as u64) << 32
}

/// Simulated memory for the tests: a page allocator over a map of pages.
#[cfg(test)]
pub mod sim {
    use super::{Mem, PAGE};
    use alloc::collections::BTreeMap;
    use alloc::vec;
    use alloc::vec::Vec;

    /// Pages by physical address; allocation counts up from 1 GiB.
    #[derive(Default)]
    pub struct SimMem {
        /// The pages.
        pub pages: BTreeMap<u64, Vec<u8>>,
        next: u64,
        /// Pages still allowed (`None`: unlimited).
        pub limit: Option<usize>,
    }

    impl SimMem {
        /// Empty memory.
        pub fn new() -> SimMem {
            SimMem {
                next: 0x4000_0000,
                ..Default::default()
            }
        }

        fn page(&mut self, phys: u64) -> &mut Vec<u8> {
            let base = phys & !(PAGE - 1);
            self.pages
                .get_mut(&base)
                .unwrap_or_else(|| panic!("access to unallocated page {base:#x}"))
        }
    }

    impl Mem for SimMem {
        fn alloc(&mut self, pages: usize) -> Option<u64> {
            if let Some(l) = self.limit.as_mut() {
                *l = l.checked_sub(pages)?;
            }
            let a = self.next;
            for i in 0..pages as u64 {
                self.pages.insert(a + i * PAGE, vec![0; PAGE as usize]);
            }
            self.next += pages as u64 * PAGE;
            Some(a)
        }

        fn free(&mut self, phys: u64, pages: usize) {
            for i in 0..pages as u64 {
                self.pages.remove(&(phys + i * PAGE));
            }
        }

        fn write(&mut self, phys: u64, data: &[u8]) {
            for (i, b) in data.iter().enumerate() {
                let a = phys + i as u64;
                self.page(a)[(a % PAGE) as usize] = *b;
            }
        }

        fn read(&mut self, phys: u64, out: &mut [u8]) {
            for (i, b) in out.iter_mut().enumerate() {
                let a = phys + i as u64;
                *b = self.page(a)[(a % PAGE) as usize];
            }
        }
    }
}
