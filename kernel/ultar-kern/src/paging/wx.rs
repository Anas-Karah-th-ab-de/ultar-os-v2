//! W^X in the kernel's identity map (PRE-PRODUCTION-READY P1.1, remediation plan 3.3 / K-04,
//! `docs/integration/kernel-cpu-schutz.md`).
//!
//! `paging::init` maps all memory with 2-MiB pages that are writable and executable. Once the
//! kernel's memory allocator runs, [`protect`] turns that into W^X without exceptions:
//! - the kernel image (its PE sections, found through `__ImageBase`) gets 4-KiB pages: code is
//!   executable and read-only, read-only data and the headers are read-only and not executable,
//!   writable data is writable and not executable;
//! - every other page of memory and devices (2-MiB and 1-GiB pages included) becomes not executable.
//!   Code outside the image runs only for a bounded time and never on a writable page: the start
//!   code of the other cores (`apic::start_aps`: written while not executable, executable only while
//!   it is read-only, not executable again once the cores run) and the firmware's runtime code
//!   (`firmware.rs`: executable only during a runtime call).
//!
//! Without NX the kernel does not start ([`nx_required`]); [`count`] walks the page tables and
//! counts pages that are writable and executable at once (`/proc/ultar/sicherheit`, CI: 0).

use super::{kernel_pml4, nx, tab, table_page, ADDR, HUGE, NX, P, PCD, PWT, W};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

mod count;
pub mod firmware;
pub use count::count;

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
/// Where the image lies (for [`count`]: executable pages outside it).
static IMAGE: AtomicU64 = AtomicU64::new(0);
static IMAGE_END: AtomicU64 = AtomicU64::new(0);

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
        let mut img = Image {
            base,
            size: size.next_multiple_of(PAGE),
            sections: [(0, 0, Kind::ReadOnly); MAX_SECTIONS],
            n: count,
        };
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
        self.sections[..self.n]
            .iter()
            .find(|&&(at, len, _)| off >= at && off < at + len)
            .map_or(Kind::ReadOnly, |s| s.2)
    }

    /// Whether physical address `pa` lies in the image.
    fn holds(&self, pa: u64) -> bool {
        pa >= self.base && pa < self.base + self.size
    }
}

/// Turns the identity map into W^X (see the module). `runtime_code`: the firmware's runtime code
/// (start, end), from the memory map. Called once, after `mem::init` and before other cores start.
/// `false`: the image could not be read (the caller refuses to start).
///
/// # Safety
/// Only on the boot core, before any other core or process uses the kernel's tables.
// SAFETY: the caller's duty above; the tables changed are the kernel's own identity map.
pub unsafe fn protect(runtime_code: &[(u64, u64)]) -> bool {
    if nx() == 0 {
        return false;
    }
    // SAFETY: the linker's symbol marks the start of the loaded image, whose headers stay mapped.
    let base = core::ptr::addr_of!(__ImageBase) as u64;
    let Some(img) = (unsafe { Image::read(base) }) else {
        crate::kprintln!("{}", crate::msg::WX_NO_IMAGE);
        return false;
    };
    let pml4 = kernel_pml4();
    for i4 in 0..512u64 {
        let l4 = tab(pml4)[i4 as usize];
        if l4 & P == 0 {
            continue;
        }
        for i3 in 0..512u64 {
            let l3 = &mut tab(l4)[i3 as usize];
            if *l3 & P != 0 && *l3 & HUGE != 0 {
                // a 1-GiB page never holds code
                *l3 |= NX;
            } else if *l3 & P != 0 {
                if !protect_directory(*l3, (i4 << 39) | (i3 << 30), &img) {
                    return false;
                }
            }
        }
    }
    super::flush_all();
    ON.store(true, Ordering::Relaxed);
    IMAGE.store(img.base, Ordering::Relaxed);
    IMAGE_END.store(img.base + img.size, Ordering::Relaxed);
    let (c, r, w) = img.counts();
    CODE.store(c, Ordering::Relaxed);
    READ_ONLY.store(r, Ordering::Relaxed);
    WRITABLE.store(w, Ordering::Relaxed);
    crate::kprintln!("{}", crate::msg::wx_on(c, r, w));
    firmware::setup(runtime_code);
    true
}

/// W^X for the 1 GiB of the page directory `l3` at `va`. `false`: no page for a table was left.
fn protect_directory(l3: u64, va: u64, img: &Image) -> bool {
    for i2 in 0..512u64 {
        let va = va | (i2 << 21);
        let l2 = &mut tab(l3)[i2 as usize];
        if *l2 & P == 0 {
            continue;
        }
        if va < img.base + img.size && va + TWO_MIB > img.base {
            if !split_image_block(l2, va, img) {
                return false;
            }
        } else if *l2 & HUGE != 0 {
            *l2 |= NX;
        } else {
            // a table of 4-KiB pages (a guard page below a kernel stack)
            for e in tab(*l2).iter_mut() {
                *e |= NX;
            }
        }
    }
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
/// page; the pages around the image are writable and not executable. `false`: no page for the
/// table was left.
fn split_image_block(l2: &mut u64, va: u64, img: &Image) -> bool {
    let pt = split(l2);
    for (i, e) in tab(pt).iter_mut().enumerate() {
        let pa = va + i as u64 * PAGE;
        if *e & P == 0 {
            continue;
        }
        let keep = *e & (ADDR | PWT | PCD | HUGE);
        *e = if img.holds(pa) {
            keep | img.kind_at(pa - img.base).bits()
        } else {
            keep | P | W | NX
        };
    }
    true
}

/// The table of 4-KiB pages behind the directory entry `l2`; a 2-MiB page becomes such a table
/// first, each page with the rights and the memory type the 2-MiB page had.
fn split(l2: &mut u64) -> u64 {
    if *l2 & HUGE == 0 {
        return *l2 & ADDR;
    }
    let pt = table_page();
    let rights = (*l2 & (P | W | NX | PWT | PCD)) | if *l2 & PAT_2M != 0 { HUGE } else { 0 };
    let base = *l2 & ADDR & !(TWO_MIB - 1);
    for (i, e) in tab(pt).iter_mut().enumerate() {
        *e = (base + i as u64 * PAGE) | rights;
    }
    *l2 = pt | P | W;
    pt
}

/// Gives the identity-mapped 4-KiB page at `va` exactly the rights `bits` (out of `P`, `W`, `NX`);
/// the 2-MiB page around it becomes a table of 4-KiB pages first. Only this core's translation is
/// dropped. `false`: `va` is not in the identity map.
pub fn set_page(va: u64, bits: u64) -> bool {
    let mut t = kernel_pml4();
    for sh in [39u64, 30] {
        let e = tab(t)[((va >> sh) & 511) as usize];
        if e & P == 0 || (sh == 30 && e & HUGE != 0) {
            return false;
        }
        t = e & ADDR;
    }
    let l2 = &mut tab(t)[((va >> 21) & 511) as usize];
    if *l2 & P == 0 {
        return false;
    }
    let pt = split(l2);
    let e = &mut tab(pt)[((va >> 12) & 511) as usize];
    *e = (*e & !(P | W | NX)) | (bits & (P | W | NX));
    // SAFETY: drops the translation of one address on this core.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) va) };
    true
}

/// [`set_page`] with the rights of `kind`.
pub fn set_kind(va: u64, kind: Kind) -> bool {
    set_page(va, kind.bits())
}

/// The NX bit for an identity mapping made now (none before [`protect`]).
pub fn new_mapping() -> u64 {
    if ON.load(Ordering::Relaxed) {
        nx()
    } else {
        0
    }
}

/// The lines for `/proc/ultar/sicherheit`: the state, the pages counted by [`count`] and the
/// firmware's runtime code.
pub fn text() -> alloc::string::String {
    if !ON.load(Ordering::Relaxed) {
        return crate::msg::WX_OFF.into();
    }
    let state = crate::msg::wx_state(
        CODE.load(Ordering::Relaxed),
        READ_ONLY.load(Ordering::Relaxed),
        WRITABLE.load(Ordering::Relaxed),
        selfcheck(),
    );
    let n = count();
    alloc::format!(
        "{state}\n{}\n{}",
        crate::msg::wx_count(n.wx, n.foreign_exec, n.tables),
        firmware::text()
    )
}

/// Without NX there is no W^X: the kernel refuses to start (a clear message on the screen and the
/// serial line, then it stops). Called before `paging::init`.
pub fn nx_required() {
    // CPUID 0x8000_0001 EDX bit 20: NX (Intel calls it XD; a firmware setting can hide it)
    if core::arch::x86_64::__cpuid(0x8000_0000).eax >= 0x8000_0001
        && core::arch::x86_64::__cpuid(0x8000_0001).edx & (1 << 20) != 0
    {
        return;
    }
    crate::console::grafik(false);
    crate::kprintln!("{}", crate::msg::NX_MISSING);
    crate::arch::halt_forever()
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
