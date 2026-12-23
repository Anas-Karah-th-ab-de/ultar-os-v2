//! Anonymous shared memory objects (`memfd_create`) with seals, and the shared page mappings of the
//! address spaces (`MAP_SHARED` of such an object, and of the framebuffer).
//!
//! An object owns whole zeroed pages, allocated when it grows (charged to the group of the process
//! that grows it) and freed when the last descriptor and the last mapping are gone. A mapping puts the
//! object's own pages into the page table *without* the page-ownership bit, so neither `munmap` nor the
//! end of the address space frees them; the address space keeps the object alive while it maps it
//! (`paging::Shared`). While any mapping exists the object cannot shrink (`EBUSY`): no page that a
//! process can still reach is ever given back.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

const EPERM: i64 = 1;
const ENOMEM: i64 = 12;
const EIO: i64 = 5;
const EBUSY: i64 = 16;
const EINVAL: i64 = 22;
const EFBIG: i64 = 27;

/// `F_SEAL_SEAL`, `F_SEAL_SHRINK`, `F_SEAL_GROW`, `F_SEAL_WRITE`, `F_SEAL_FUTURE_WRITE`.
pub const SEAL_SEAL: u32 = 1;
pub const SEAL_SHRINK: u32 = 2;
pub const SEAL_GROW: u32 = 4;
pub const SEAL_WRITE: u32 = 8;
pub const SEAL_FUTURE_WRITE: u32 = 16;
const SEALS_ALL: u32 = 31;
/// `MFD_CLOEXEC`, `MFD_ALLOW_SEALING`.
pub const MFD_CLOEXEC: u64 = 1;
pub const MFD_ALLOW_SEALING: u64 = 2;
/// Largest object (the same bound as a file of the RAM layer).
pub const MAX_BYTES: u64 = 1 << 32;

/// Reads the content of `pages` pages from page `first` on (`None`: the read failed).
pub type Reader = alloc::boxed::Box<dyn Fn(u64, usize) -> Option<Vec<u8>> + Send + Sync>;
/// Pages a small read of a disk file takes along (512 KiB).
const AHEAD: usize = 128;
/// Bytes of a disk file that is only read, not mapped, that stay in memory in any case.
const PASSING: u64 = 64 << 20;
/// Pages a [`Reader`] is asked for at once (4 MiB).
const READ_AHEAD: usize = 1024;

/// Writes the zeroed page `p` out of the CPU's caches: it was zeroed through the kernel's
/// cached view, and a write-combining user or a non-coherent GPU must not miss those zeros nor
/// have a cache line written over its data later.
fn flush_page(p: u64) {
    for line in (p..p + 4096).step_by(64) {
        // SAFETY: `line` lies in the page just allocated, identity-mapped in the kernel.
        unsafe { core::arch::x86_64::_mm_clflush(line as *const u8) };
    }
}

/// Zeroes the run at `base` (`bytes`, a multiple of 8) with stores that go around the CPU's caches
/// (`movnti`, a line still in a cache is written back and dropped first): what a write-combining user
/// or a non-coherent GPU reads is the zero, as after zeroing and flushing every line ([`flush_page`]),
/// at a fraction of the cost (a model of 36 GB in GPU buffers is 560 million flushed lines).
fn zero_uncached(base: u64, bytes: u64) {
    for at in (base..base + bytes).step_by(8) {
        // SAFETY: `at` lies in the run just taken from the allocator (identity-mapped, 8-aligned).
        unsafe { core::arch::x86_64::_mm_stream_si64(at as *mut i64, 0) };
    }
    // SAFETY: orders the streaming stores before the pages are handed out.
    unsafe { core::arch::x86_64::_mm_sfence() };
}

/// Pages of a contiguous run of a GPU buffer (2 MiB).
const RUN_PAGES: usize = 512;

/// A page of an object that has no memory yet.
const HOLE: u64 = 0;

/// One memory object. It is sparse like Linux' memory files: a page gets memory when it is first
/// written or mapped; until then it is a hole that reads as zero and costs nothing (Mesa makes
/// 1 GiB objects and uses a few megabytes of them).
pub struct MemObj {
    /// One entry per page of the size: the page's address, or [`HOLE`].
    pages: Mutex<Vec<u64>>,
    /// Where the content of a hole comes from (a file on a disk); `None`: holes are zero.
    source: Option<Reader>,
    /// Mapped write-combining, past the CPU's caches (GPU buffers the GT reads without looking
    /// into them): new pages are flushed out of the caches before anyone sees them.
    write_combining: bool,
    /// GPU buffers: their memory comes in contiguous 2 MiB runs where it can (the GPU maps a run
    /// with one entry and needs far fewer translations). First page index → address of the run.
    runs: Option<Mutex<alloc::collections::BTreeMap<usize, u64>>>,
    size: AtomicU64,
    seals: AtomicU32,
    /// Mappings of the object in any address space; `writable_maps`: those with write access.
    maps: AtomicU64,
    writable_maps: AtomicU64,
    /// The process (thread group) that made this object with `memfd_create`, 0 for every other
    /// object. Only that process may make a read-only mapping of it executable (a JIT's code
    /// heap, `syscall.rs` `sys_mprotect`).
    maker: AtomicU64,
    /// Pages read from the source since they were last given back ([`MemObj::make_room`]).
    read_ahead: AtomicU64,
}

impl MemObj {
    /// Empty object; without `MFD_ALLOW_SEALING` it carries `F_SEAL_SEAL` (no seal can be added).
    pub fn new(sealing: bool) -> MemObj {
        MemObj {
            pages: Mutex::new(Vec::new()),
            source: None,
            write_combining: false,
            runs: None,
            size: AtomicU64::new(0),
            seals: AtomicU32::new(if sealing { 0 } else { SEAL_SEAL }),
            maps: AtomicU64::new(0),
            writable_maps: AtomicU64::new(0),
            maker: AtomicU64::new(0),
            read_ahead: AtomicU64::new(0),
        }
    }

    /// A read-only object of `size` bytes whose pages come from `source` when they are first
    /// read or mapped (a large file of a disk). `None`: no memory for the page list.
    pub fn from_source(size: u64, source: Reader) -> Option<MemObj> {
        let mut pages = Vec::new();
        let n = size.div_ceil(4096) as usize;
        if pages.try_reserve_exact(n).is_err() {
            return None;
        }
        pages.resize(n, HOLE);
        Some(MemObj {
            pages: Mutex::new(pages),
            source: Some(source),
            write_combining: false,
            runs: None,
            size: AtomicU64::new(size),
            seals: AtomicU32::new(SEALS_ALL),
            maps: AtomicU64::new(0),
            writable_maps: AtomicU64::new(0),
            maker: AtomicU64::new(0),
            read_ahead: AtomicU64::new(0),
        })
    }

    /// Like [`MemObj::from_source`] for a file open for writing (`filemap.rs`): its pages may be
    /// changed and it may grow; pages nobody touched stay on the disk.
    pub fn from_file(size: u64, source: Reader) -> Option<MemObj> {
        let obj = MemObj::from_source(size, source)?;
        obj.seals.store(SEAL_SEAL, Ordering::SeqCst);
        Some(obj)
    }

    /// The next run of pages with memory from page `from` on: first page and count (at most `max`).
    pub fn present(&self, from: usize, max: usize) -> Option<(usize, usize)> {
        let pages = self.pages.lock();
        let first = (from..pages.len()).find(|k| pages[*k] != HOLE)?;
        let n = pages[first..].iter().take(max).take_while(|p| **p != HOLE).count();
        Some((first, n))
    }

    /// An empty GPU buffer: memory in 2 MiB runs where it can; `write_combining` as the field says.
    pub fn new_gpu(write_combining: bool) -> MemObj {
        MemObj {
            pages: Mutex::new(Vec::new()),
            source: None,
            write_combining,
            runs: Some(Mutex::new(alloc::collections::BTreeMap::new())),
            size: AtomicU64::new(0),
            seals: AtomicU32::new(SEAL_SEAL),
            maps: AtomicU64::new(0),
            writable_maps: AtomicU64::new(0),
            maker: AtomicU64::new(0),
            read_ahead: AtomicU64::new(0),
        }
    }

    /// The process that made this object with `memfd_create` (0: none).
    pub fn maker(&self) -> u64 {
        self.maker.load(Ordering::Relaxed)
    }

    /// Whether mappings of this object bypass the CPU's caches.
    pub fn write_combining(&self) -> bool {
        self.write_combining
    }

    pub fn size(&self) -> u64 {
        self.size.load(Ordering::SeqCst)
    }

    pub fn seals(&self) -> u32 {
        self.seals.load(Ordering::SeqCst)
    }

    /// Pages that hold data (for `st_blocks`).
    pub fn pages(&self) -> u64 {
        self.pages.lock().iter().filter(|p| **p != HOLE).count() as u64
    }

    /// Gives every hole in `pages[first..first + n]` a page (charged to the caller's group):
    /// zeroed, or with what the source reads. `Err(-ENOMEM)`: memory is out, `Err(-EIO)`: the
    /// source's read failed; the pages filled so far stay (in order: the holes left begin at the
    /// page that failed).
    fn fill(&self, pages: &mut [u64], first: usize, n: usize) -> Result<(), i64> {
        let Some(read) = &self.source else {
            let mut i = first;
            while i < first + n {
                if pages[i] != HOLE {
                    i += 1;
                    continue;
                }
                if self.fill_run(pages, i) {
                    i += RUN_PAGES;
                    continue;
                }
                let Some(p) = crate::mem::alloc_page() else { return Err(-ENOMEM) };
                if self.write_combining {
                    flush_page(p);
                }
                pages[i] = p;
                i += 1;
            }
            if self.write_combining {
                // SAFETY: orders the flushes before the pages are handed out.
                unsafe { core::arch::x86_64::_mm_mfence() };
            }
            return Ok(());
        };
        let (mut i, end) = (first, first + n);
        while i < end {
            if pages[i] != HOLE {
                i += 1;
                continue;
            }
            // a run of holes, read at once
            let stop = (i..end.min(i + READ_AHEAD)).find(|k| pages[*k] != HOLE).unwrap_or(end.min(i + READ_AHEAD));
            let Some(data) = read(i as u64, stop - i).filter(|d| d.len() >= (stop - i) * 4096) else { return Err(-EIO) };
            for (k, chunk) in (i..stop).zip(data.chunks_exact(4096)) {
                let Some(p) = crate::mem::alloc_page() else { return Err(-ENOMEM) };
                // SAFETY: `p` is a fresh page (identity-mapped); `chunk` is 4096 bytes.
                unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), p as *mut u8, 4096) };
                pages[k] = p;
                self.read_ahead.fetch_add(1, Ordering::Relaxed);
            }
            i = stop;
        }
        Ok(())
    }

    /// For a GPU buffer: one contiguous run for the pages from `i` on, if `i` starts a run of the
    /// object, all its pages are holes and memory for it is there. `false`: not done.
    fn fill_run(&self, pages: &mut [u64], i: usize) -> bool {
        let Some(runs) = &self.runs else { return false };
        if i % RUN_PAGES != 0 || i + RUN_PAGES > pages.len() || pages[i..i + RUN_PAGES].iter().any(|p| *p != HOLE) {
            return false;
        }
        let Ok(base) = crate::mem::alloc_run(RUN_PAGES as u64, crate::heap::context(), true) else { return false };
        let bytes = RUN_PAGES as u64 * 4096;
        if self.write_combining {
            zero_uncached(base, bytes);
        } else {
            // SAFETY: the run was just taken from the allocator and is identity-mapped in the kernel.
            unsafe { core::ptr::write_bytes(base as *mut u8, 0, bytes as usize) };
        }
        for (k, slot) in pages[i..i + RUN_PAGES].iter_mut().enumerate() {
            *slot = base + k as u64 * 4096;
        }
        runs.lock().insert(i, base);
        true
    }

    /// Shrinking a GPU buffer to `want` pages: its runs beyond go back whole (their pages become
    /// holes); a run the new end cuts is refused.
    fn drop_runs(&self, pages: &mut [u64], want: usize) -> Result<(), i64> {
        let Some(runs) = &self.runs else { return Ok(()) };
        let mut runs = runs.lock();
        if runs.keys().any(|s| *s < want && want < s + RUN_PAGES) {
            return Err(-EBUSY);
        }
        let gone: Vec<(usize, u64)> = runs.range(want..).map(|(s, b)| (*s, *b)).collect();
        for (start, base) in gone {
            runs.remove(&start);
            pages[start..start + RUN_PAGES].fill(HOLE);
            crate::mem::free_run(base, RUN_PAGES as u64);
        }
        Ok(())
    }

    /// `ftruncate`: grow with holes or shrink.
    pub fn set_size(&self, len: u64) -> Result<(), i64> {
        if len > MAX_BYTES {
            return Err(-EFBIG);
        }
        let mut pages = self.pages.lock();
        let now = self.size();
        let seals = self.seals();
        if len < now && seals & SEAL_SHRINK != 0 || len > now && seals & SEAL_GROW != 0 {
            return Err(-EPERM);
        }
        let want = len.div_ceil(4096) as usize;
        if want < pages.len() && self.maps.load(Ordering::SeqCst) > 0 {
            // a page another process can still reach is never given back
            return Err(-EBUSY);
        }
        let more = want.saturating_sub(pages.len());
        if pages.try_reserve(more).is_err() {
            return Err(-ENOMEM);
        }
        if pages.len() < want {
            pages.resize(want, HOLE);
        }
        if want < pages.len() {
            self.drop_runs(&mut pages, want)?;
        }
        while pages.len() > want {
            if let Some(p) = pages.pop().filter(|p| *p != HOLE) {
                crate::mem::free_page(p);
            }
        }
        // the bytes of a partly used last page beyond the new end read as zero again
        if len % 4096 != 0 {
            if let Some(&last) = pages.last().filter(|p| **p != HOLE) {
                let from = (len % 4096) as usize;
                // SAFETY: `last` is a page of this object, identity-mapped in the kernel; the range lies in it.
                unsafe { core::ptr::write_bytes((last + from as u64) as *mut u8, 0, 4096 - from) };
            }
        }
        self.size.store(len, Ordering::SeqCst);
        Ok(())
    }

    /// `F_ADD_SEALS`.
    pub fn add_seals(&self, add: u32) -> Result<(), i64> {
        if add & !SEALS_ALL != 0 {
            return Err(-EINVAL);
        }
        if self.seals() & SEAL_SEAL != 0 {
            return Err(-EPERM);
        }
        // a write seal while a writable shared mapping exists would not hold
        if add & SEAL_WRITE != 0 && self.writable_maps.load(Ordering::SeqCst) > 0 {
            return Err(-EBUSY);
        }
        self.seals.fetch_or(add, Ordering::SeqCst);
        Ok(())
    }

    /// Before a read of a disk file at page `at`: a small read takes the pages behind it along, and a file
    /// that only passes through (a film, a copy; nothing maps it) does not stay in memory whole – when its
    /// pages hold more than a quarter of the free memory ([`PASSING`] at least), they go again. Before
    /// 23.12.2026 a file read once took its whole size until it was closed.
    fn make_room(&self, pages: &mut [u64], at: usize) {
        if pages.get(at) != Some(&HOLE) {
            return;
        }
        // only what the disk still has: never the pages of a file open for writing. A mapping counts itself
        // before it asks for pages (`Backing::of`), and that waits for the lock held here
        let clean = self.seals() & SEAL_WRITE != 0 && self.maps.load(Ordering::SeqCst) == 0;
        let most = PASSING.max(crate::mem::free_bytes() / 4) / 4096;
        if clean && self.read_ahead.load(Ordering::Relaxed) > most {
            for p in pages.iter_mut().filter(|p| **p != HOLE) {
                crate::mem::free_page(core::mem::replace(p, HOLE));
            }
            self.read_ahead.store(0, Ordering::Relaxed);
        }
        // (an error or refused memory here is the read's own to report)
        let _ = self.fill(pages, at, AHEAD.min(pages.len() - at));
    }

    /// Copy out up to `n` bytes from `pos` (empty at or past the end). `Err(-ENOMEM)`: no memory
    /// for the copy or the pages; `Err(-EIO)`: the disk behind the object could not be read. When
    /// the reading of a disk file fails after some of the bytes, those come back (a short read)
    /// and the next call reports the error – never zeros in place of what the disk holds.
    pub fn read(&self, pos: u64, n: usize) -> Result<Vec<u8>, i64> {
        let size = self.size();
        let mut end = size.min(pos.saturating_add(n as u64));
        let mut out = Vec::new();
        if pos >= end {
            return Ok(out);
        }
        if !crate::mem::try_reserve(&mut out, (end - pos) as usize) {
            return Err(-ENOMEM);
        }
        let mut pages = self.pages.lock();
        if self.source.is_some() {
            // what a disk file holds is read now
            self.make_room(&mut pages, (pos / 4096) as usize);
            let (first, last) = ((pos / 4096) as usize, (end.div_ceil(4096) as usize).min(pages.len()));
            if first < last {
                if let Err(e) = self.fill(&mut pages, first, last - first) {
                    // the pages before the first one left empty were read
                    let good = (first..last).find(|&k| pages[k] == HOLE).unwrap_or(last) as u64 * 4096;
                    if good <= pos {
                        return Err(e);
                    }
                    end = end.min(good);
                }
            }
        }
        let mut at = pos;
        while at < end {
            let (page, off) = ((at / 4096) as usize, at % 4096);
            let k = (4096 - off).min(end - at);
            let Some(&pa) = pages.get(page) else { break };
            if pa == HOLE {
                out.resize(out.len() + k as usize, 0);
                at += k;
                continue;
            }
            // SAFETY: `pa` is a page of this object (identity-mapped); `off + k` stays inside it.
            out.extend_from_slice(unsafe { core::slice::from_raw_parts((pa + off) as *const u8, k as usize) });
            at += k;
        }
        Ok(out)
    }

    /// Write `data` at `pos`, growing the object if needed (seals permitting).
    pub fn write(&self, pos: u64, data: &[u8]) -> Result<usize, i64> {
        if self.seals() & (SEAL_WRITE | SEAL_FUTURE_WRITE) != 0 {
            return Err(-EPERM);
        }
        let end = pos.checked_add(data.len() as u64).ok_or(-EFBIG)?;
        if end > self.size() {
            self.set_size(end)?;
        }
        let mut pages = self.pages.lock();
        let (first, last) = ((pos / 4096) as usize, (end.div_ceil(4096) as usize).min(pages.len()));
        if first < last {
            self.fill(&mut pages, first, last - first)?;
        }
        let mut done = 0usize;
        while done < data.len() {
            let at = pos + done as u64;
            let (page, off) = ((at / 4096) as usize, at % 4096);
            let k = ((4096 - off) as usize).min(data.len() - done);
            let Some(&pa) = pages.get(page) else { break };
            // SAFETY: `pa` is a page of this object (identity-mapped); `off + k` stays inside it.
            unsafe { core::ptr::copy_nonoverlapping(data[done..].as_ptr(), (pa + off) as *mut u8, k) };
            done += k;
        }
        Ok(done)
    }

    /// Physical addresses of the object's pages in `[off, off + len)` (both page-aligned); a range that
    /// reaches beyond the object yields only the pages it has. Holes in the range get their memory
    /// now: what is mapped is real. `None`: no memory for the pages or the list.
    pub fn frames(&self, off: u64, len: u64) -> Option<Vec<u64>> {
        let mut pages = self.pages.lock();
        let first = ((off / 4096) as usize).min(pages.len());
        let n = ((len / 4096) as usize).min(pages.len() - first);
        self.fill(&mut pages, first, n).ok()?;
        let slice = &pages[first..first + n];
        let mut out = Vec::new();
        if !crate::mem::try_reserve(&mut out, n) {
            return None;
        }
        out.extend_from_slice(slice);
        Some(out)
    }

    /// A mapping was made (`writable`: with write access) or removed.
    /// Number of mappings of the object (in all address spaces).
    pub fn map_count(&self) -> u64 {
        self.maps.load(Ordering::SeqCst)
    }

    pub fn mapped(&self, writable: bool, add: bool) {
        let step = |c: &AtomicU64| {
            if add {
                c.fetch_add(1, Ordering::SeqCst);
            } else {
                c.fetch_sub(1, Ordering::SeqCst);
            }
        };
        step(&self.maps);
        if writable {
            step(&self.writable_maps);
        }
    }
}

impl Drop for MemObj {
    fn drop(&mut self) {
        let pages = self.pages.get_mut();
        if let Some(runs) = self.runs.as_mut() {
            for (start, base) in core::mem::take(runs.get_mut()) {
                pages[start..start + RUN_PAGES].fill(HOLE);
                crate::mem::free_run(base, RUN_PAGES as u64);
            }
        }
        for p in pages.drain(..).filter(|p| *p != HOLE) {
            crate::mem::free_page(p);
        }
    }
}

/// What a shared mapping maps, from which byte offset: an object (kept alive by the mapping, counted in
/// its mappings) or framebuffer `.0` (counted in [`FB_MAPPINGS`]).
pub enum Backing {
    Obj(Arc<MemObj>, bool, u64),
    Framebuffer(u8, u64),
    /// Register pages or a DMA buffer of a device bound to a driver process (`svcdev/pci.rs`).
    Pci(Arc<crate::svcdev::pci::Mapping>),
}

/// Live mappings of each framebuffer: a mode switch replaces the buffer, so it waits until there are none.
static FB_MAPPINGS: [core::sync::atomic::AtomicUsize; 2] = [const { core::sync::atomic::AtomicUsize::new(0) }; 2];

/// Whether a program has framebuffer `idx` mapped.
pub fn fb_mapped(idx: u8) -> bool {
    FB_MAPPINGS.get(idx as usize).is_some_and(|n| n.load(core::sync::atomic::Ordering::SeqCst) > 0)
}

impl Backing {
    /// A new mapping of framebuffer `idx` from `off` on.
    pub fn framebuffer(idx: u8, off: u64) -> Backing {
        if let Some(n) = FB_MAPPINGS.get(idx as usize) {
            n.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        }
        Backing::Framebuffer(idx, off)
    }

    /// A new mapping of `obj` from `off` on.
    pub fn of(obj: Arc<MemObj>, writable: bool, off: u64) -> Backing {
        obj.mapped(writable, true);
        Backing::Obj(obj, writable, off)
    }

    /// Physical pages of the first `len` bytes of the mapping (fewer if the object or screen is smaller).
    pub fn frames(&self, len: u64) -> Option<Vec<u64>> {
        match self {
            Backing::Obj(o, _, off) => o.frames(*off, len),
            Backing::Framebuffer(idx, off) => {
                let fb = crate::grafik::fb(*idx)?;
                let size = (fb.stride as u64 * fb.height as u64 * 4).div_ceil(4096) * 4096;
                let n = len.min(size.saturating_sub(*off)) / 4096;
                let mut out = Vec::new();
                if !crate::mem::try_reserve(&mut out, n as usize) {
                    return None;
                }
                out.extend((0..n).map(|i| fb.base + off + i * 4096));
                Some(out)
            }
            Backing::Pci(m) => m.frames(len),
        }
    }

    /// Whether this maps a memory object the process `tgid` made itself with `memfd_create`
    /// (never a file, the framebuffer, a GPU buffer or an object that came from another process).
    pub fn own_object(&self, tgid: u64) -> bool {
        matches!(self, Backing::Obj(o, ..) if tgid != 0 && o.maker() == tgid && !o.write_combining())
    }

    /// Makes a read-only mapping of an object writable (as Linux does for a descriptor opened for
    /// writing): counted like a writable mapping from now on, refused under a write seal.
    pub fn make_writable(&mut self) -> bool {
        match self {
            Backing::Obj(_, true, _) => true,
            Backing::Obj(o, w, _) => {
                if o.seals() & (SEAL_WRITE | SEAL_FUTURE_WRITE) != 0 {
                    return false;
                }
                o.writable_maps.fetch_add(1, Ordering::SeqCst);
                *w = true;
                true
            }
            Backing::Framebuffer(..) | Backing::Pci(_) => false,
        }
    }

    /// Whether the mapping may be written (a sealed object refuses new writable mappings).
    pub fn writable(&self) -> bool {
        match self {
            Backing::Obj(_, w, _) => *w,
            Backing::Framebuffer(..) | Backing::Pci(_) => true,
        }
    }
}

impl Clone for Backing {
    fn clone(&self) -> Backing {
        match self {
            Backing::Obj(o, w, off) => Backing::of(o.clone(), *w, *off),
            Backing::Framebuffer(idx, off) => Backing::framebuffer(*idx, *off),
            Backing::Pci(m) => Backing::Pci(m.clone()),
        }
    }
}

impl Drop for Backing {
    fn drop(&mut self) {
        match self {
            Backing::Obj(o, writable, _) => {
                o.mapped(*writable, false);
                // the last mapping of a mapped file stores it (filemap.rs)
                crate::filemap::unmapped(o);
            }
            Backing::Framebuffer(idx, _) => {
                if let Some(n) = FB_MAPPINGS.get(*idx as usize) {
                    n.fetch_sub(1, core::sync::atomic::Ordering::SeqCst);
                }
            }
            Backing::Pci(_) => {}
        }
    }
}

/// `fallocate(fd, mode, off, len)` on a memory object (`None`: `fd` is none). Mode 0 grows the object
/// to `off + len` (seals permitting) and gives the range its memory; `FALLOC_FL_KEEP_SIZE` does the
/// same without growing; other modes are not supported.
pub fn fallocate(fd: u64, mode: u64, off: u64, len: u64) -> Option<i64> {
    let obj = crate::syscall::with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(crate::proc::FdKind::Mem(m, _)) => Some(m.clone()),
        _ => None,
    })
    .flatten()?;
    const KEEP_SIZE: u64 = 1;
    let Some(end) = off.checked_add(len).filter(|_| len > 0 && (off as i64) >= 0) else { return Some(-EINVAL) };
    if mode & !KEEP_SIZE != 0 {
        return Some(-95);
    }
    if mode == 0 && end > obj.size() {
        // RLIMIT_FSIZE as for ftruncate (rlimit::regel)
        if let Err(e) = crate::rlimit::fsize_laenge(obj.size(), end) {
            return Some(e);
        }
        if let Err(e) = obj.set_size(end) {
            return Some(e);
        }
    }
    let first = off / 4096 * 4096;
    Some(if obj.frames(first, end.div_ceil(4096) * 4096 - first).is_some() { 0 } else { -ENOMEM })
}

/// `memfd_create(name, flags)`: the descriptor of a new object.
pub fn create(flags: u64) -> i64 {
    if flags & !(MFD_CLOEXEC | MFD_ALLOW_SEALING) != 0 {
        return -EINVAL;
    }
    let obj = Arc::new(MemObj::new(flags & MFD_ALLOW_SEALING != 0));
    obj.maker.store(crate::syscall::with(|p| p.tgid).unwrap_or(0), Ordering::Relaxed);
    let fd = crate::proc::Fd { kind: crate::proc::FdKind::Mem(obj, 0), cloexec: flags & MFD_CLOEXEC != 0, flags: 2 };
    crate::syscall::with(|p| p.add_fd(fd, 0)).unwrap_or(-9)
}
