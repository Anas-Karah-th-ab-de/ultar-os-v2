//! W^X in the kernel's identity map (PRE-PRODUCTION-READY P1.1, `docs/integration/kernel-cpu-schutz.md`).
//!
//! `paging::init` maps all memory with 2-MiB pages that are writable and executable. Once the
//! kernel's memory allocator runs, [`protect`] turns that into W^X:
//! - the kernel image (its PE sections, found through `__ImageBase`) gets 4-KiB pages: code is
//!   executable and read-only, read-only data and the headers are read-only and not executable,
//!   writable data is writable and not executable;
//! - every other 2-MiB page of memory and devices becomes not executable, with two exceptions that
//!   run code outside the image: the first 2 MiB (the start code of the other cores lies below
//!   1 MiB, `apic::start_aps`) and the firmware's runtime code (memory type 5, `efi::runtime`).
//!
//! Mappings made later (`map_identity`) are not executable from then on. Nothing changes when the
//! processor has no NX or the image cannot be read (then the kernel says so and stays as it was).

use super::{kernel_pml4, nx, tab, table_page, ADDR, HUGE, NX, P, PCD, PWT, W};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

extern "C" {
    /// The start of the kernel's PE image (the linker's symbol).
    static __ImageBase: u8;
}

const SCN_EXEC: u32 = 0x2000_0000;
const SCN_WRITE: u32 = 0x8000_0000;
const PAGE: u64 = 4096;
const TWO_MIB: u64 = 0x20_0000;
/// The PAT bit of a 2-MiB entry (bit 12); a 4-KiB entry has it at bit 7 (`HUGE`).
const PAT_2M: u64 = 1 << 12;
/// The most sections the image may have (the kernel has five).
const MAX_SECTIONS: usize = 16;

/// Whether W^X holds (new identity mappings are then not executable).
static ON: AtomicBool = AtomicBool::new(false);
/// Pages of the image by kind: code, read-only, writable (for `/proc/ultar/sicherheit`).
static CODE: AtomicU64 = AtomicU64::new(0);
static READ_ONLY: AtomicU64 = AtomicU64::new(0);
static WRITABLE: AtomicU64 = AtomicU64::new(0);

/// How a page of the image may be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Code,
    ReadOnly,
    Writable,
}

impl Kind {
    /// The rights of a 4-KiB entry for this kind.
    fn bits(self) -> u64 {
        match self {
            Kind::Code => P,
            Kind::ReadOnly => P | NX,
            Kind::Writable => P | W | NX,
        }
    }
}

/// The kernel image: its start, its size and its sections (start offset, size, kind).
pub struct Image {
    base: u64,
    size: u64,
    sections: [(u64, u64, Kind); MAX_SECTIONS],
    n: usize,
}

impl Image {
    /// Reads the PE headers at `base`. `None`: not a PE32+ image this code understands, a section
    /// both writable and executable, or sections not aligned to pages.
    ///
    /// # Safety
    /// `base` points to a loaded PE image whose headers stay readable.
    // SAFETY: the caller's duty above; reads stay within the headers the PE format names.
    pub unsafe fn read(base: u64) -> Option<Image> {
        let u16_at = |o: u64| core::ptr::read_unaligned((base + o) as *const u16) as u64;
        let u32_at = |o: u64| core::ptr::read_unaligned((base + o) as *const u32) as u64;
        if u16_at(0) != 0x5a4d {
            return None;
        }
        let nt = u32_at(0x3c);
        if nt > 0x1000 || u32_at(nt) != 0x0000_4550 || u16_at(nt + 24) != 0x20b {
            return None;
        }
        let count = u16_at(nt + 6) as usize;
        let opt = nt + 24;
        let (align, size) = (u32_at(opt + 32), u32_at(opt + 56));
        if count > MAX_SECTIONS || align % PAGE != 0 || size == 0 {
            return None;
        }
        let table = opt + u16_at(nt + 20);
        let mut img = Image { base, size: size.next_multiple_of(PAGE), sections: [(0, 0, Kind::ReadOnly); MAX_SECTIONS], n: count };
        for i in 0..count {
            let s = table + i as u64 * 40;
            let (len, at, ch) = (u32_at(s + 8), u32_at(s + 12), u32_at(s + 36) as u32);
            let kind = match (ch & SCN_EXEC != 0, ch & SCN_WRITE != 0) {
                (true, true) => return None,
                (true, false) => Kind::Code,
                (false, true) => Kind::Writable,
                (false, false) => Kind::ReadOnly,
            };
            img.sections[i] = (at, len.next_multiple_of(PAGE), kind);
        }
        Some(img)
    }

    /// The kind of the page at offset `off` of the image (headers and gaps: read-only).
    pub fn kind_at(&self, off: u64) -> Kind {
        self.sections[..self.n].iter().find(|&&(at, len, _)| off >= at && off < at + len).map_or(Kind::ReadOnly, |s| s.2)
    }

    /// Whether physical address `pa` lies in the image.
    fn holds(&self, pa: u64) -> bool {
        pa >= self.base && pa < self.base + self.size
    }
}

/// Turns the identity map into W^X (see the module). `exec`: ranges outside the image that keep
/// running code (start, end). Called once, after `mem::init` and before other cores start.
///
/// # Safety
/// Only on the boot core, before any other core or process uses the kernel's tables.
// SAFETY: the caller's duty above; the tables changed are the kernel's own identity map.
pub unsafe fn protect(exec: &[(u64, u64)]) -> bool {
    if nx() == 0 {
        return false;
    }
    // SAFETY: the linker's symbol marks the start of the loaded image, whose headers stay mapped.
    let base = core::ptr::addr_of!(__ImageBase) as u64;
    let Some(img) = (unsafe { Image::read(base) }) else {
        crate::kprintln!("{}", crate::msg::WX_NO_IMAGE);
        return false;
    };
    let keep_exec = |a: u64, len: u64| a < TWO_MIB || exec.iter().any(|&(s, e)| a < e && a + len > s);
    let pml4 = kernel_pml4();
    for i4 in 0..512u64 {
        let l4 = tab(pml4)[i4 as usize];
        if l4 & P == 0 {
            continue;
        }
        for i3 in 0..512u64 {
            let l3 = tab(l4)[i3 as usize];
            if l3 & P == 0 || l3 & HUGE != 0 {
                continue;
            }
            for i2 in 0..512u64 {
                let va = (i4 << 39) | (i3 << 30) | (i2 << 21);
                let l2 = &mut tab(l3)[i2 as usize];
                if *l2 & P == 0 {
                    continue;
                }
                if va < img.base + img.size && va + TWO_MIB > img.base {
                    if !split_image_block(l2, va, &img, keep_exec) {
                        return false;
                    }
                } else if *l2 & HUGE != 0 {
                    if !keep_exec(va, TWO_MIB) {
                        *l2 |= NX;
                    }
                } else {
                    // a table of 4-KiB pages (a guard page below a kernel stack)
                    for (i1, e) in tab(*l2).iter_mut().enumerate() {
                        if !keep_exec(va + i1 as u64 * PAGE, PAGE) {
                            *e |= NX;
                        }
                    }
                }
            }
        }
    }
    // SAFETY: reloads CR3 on this core; no other core runs yet.
    unsafe { super::flush_all() };
    ON.store(true, Ordering::Relaxed);
    let (c, r, w) = img.counts();
    CODE.store(c, Ordering::Relaxed);
    READ_ONLY.store(r, Ordering::Relaxed);
    WRITABLE.store(w, Ordering::Relaxed);
    crate::kprintln!("{}", crate::msg::wx_on(c, r, w));
    true
}

impl Image {
    /// Pages of code, read-only and writable data.
    fn counts(&self) -> (u64, u64, u64) {
        let mut n = (0, 0, 0);
        for off in (0..self.size).step_by(PAGE as usize) {
            match self.kind_at(off) {
                Kind::Code => n.0 += 1,
                Kind::ReadOnly => n.1 += 1,
                Kind::Writable => n.2 += 1,
            }
        }
        n
    }
}

/// Gives the 2-MiB block at `va` that holds part of the image 4-KiB pages with the rights of each
/// page. `false`: no page for the table was left.
fn split_image_block(l2: &mut u64, va: u64, img: &Image, keep_exec: impl Fn(u64, u64) -> bool) -> bool {
    let pt = if *l2 & HUGE != 0 {
        let pt = table_page();
        let cache = (*l2 & (PWT | PCD)) | if *l2 & PAT_2M != 0 { HUGE } else { 0 };
        let base = *l2 & ADDR & !(TWO_MIB - 1);
        for (i, e) in tab(pt).iter_mut().enumerate() {
            *e = (base + i as u64 * PAGE) | P | W | cache;
        }
        pt
    } else {
        *l2 & ADDR
    };
    for (i, e) in tab(pt).iter_mut().enumerate() {
        let pa = va + i as u64 * PAGE;
        if *e & P == 0 {
            continue;
        }
        let keep = *e & (ADDR | PWT | PCD | HUGE);
        *e = if img.holds(pa) {
            keep | img.kind_at(pa - img.base).bits()
        } else if keep_exec(pa, PAGE) {
            keep | P | W
        } else {
            keep | P | W | NX
        };
    }
    *l2 = pt | P | W;
    true
}

/// The NX bit for an identity mapping made now (none before [`protect`]).
pub fn new_mapping() -> u64 {
    if ON.load(Ordering::Relaxed) {
        nx()
    } else {
        0
    }
}

/// The line for `/proc/ultar/sicherheit`.
pub fn text() -> alloc::string::String {
    if !ON.load(Ordering::Relaxed) {
        return crate::msg::WX_OFF.into();
    }
    crate::msg::wx_state(CODE.load(Ordering::Relaxed), READ_ONLY.load(Ordering::Relaxed), WRITABLE.load(Ordering::Relaxed), selfcheck())
}

/// The rights of the kernel's own mapping of `va`: (present, writable, executable).
pub fn rights(va: u64) -> (bool, bool, bool) {
    let mut t = kernel_pml4();
    let mut acc = (true, true, true);
    for sh in [39u64, 30, 21, 12] {
        let e = tab(t)[((va >> sh) & 511) as usize];
        if e & P == 0 {
            return (false, false, false);
        }
        acc = (true, acc.1 && e & W != 0, acc.2 && e & NX == 0);
        if sh == 12 || (sh != 39 && e & HUGE != 0) {
            return acc;
        }
        t = e & ADDR;
    }
    acc
}

/// Checks W^X on the kernel's own mapping: this function's code is not writable, a static is not
/// executable, a fresh heap page is not executable. `Err`: what failed.
pub fn selfcheck() -> Result<(), &'static str> {
    static PROBE: AtomicU64 = AtomicU64::new(0);
    if !ON.load(Ordering::Relaxed) {
        return Err("aus");
    }
    let code = selfcheck as *const () as u64;
    let (_, w, x) = rights(code);
    if w || !x {
        return Err("code");
    }
    let (_, w, x) = rights(core::ptr::addr_of!(PROBE) as u64);
    if !w || x {
        return Err("daten");
    }
    let page = crate::mem::alloc_page_kernel().ok_or("speicher")?;
    let (_, _, x) = rights(page);
    crate::mem::free_page(page);
    if x {
        return Err("heap");
    }
    Ok(())
}
