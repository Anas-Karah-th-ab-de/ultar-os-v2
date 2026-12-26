//! Eigene Seitentabellen.
//!
//! Kern: 1:1-Abbildung (virtuell = physisch) mit 2-MB-Seiten über den ganzen Arbeitsspeicher und jedes
//! Geräte-Fenster (BARs, APIC). Die Tabellen dafür liegen zuerst in einem festen Vorrat im Kernabbild – so
//! hängt der Kern ab dem ersten Moment nicht mehr an den Tabellen der Firmware.
//!
//! Prozesse: eigener Adressraum je Prozess. Die Kern-Einträge werden geteilt (nur Kern-Zugriff), Benutzerseiten
//! (Bit U) liegen in eigenen Tabellen. Einträge, die dem Prozess gehören, tragen Bit 9 (`OWN`).
//! Bereich für fest gebundene Programme (ET_EXEC, z. B. Ubuntu-`busybox`): 0x40_0000 .. 0x1000_0000 –
//! dort legt der Kern selbst keinen Speicher ab (siehe mem.rs).

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

pub const P: u64 = 1;
pub const W: u64 = 2;
pub const U: u64 = 4;
pub const PWT: u64 = 8;
pub const PCD: u64 = 16;
pub const HUGE: u64 = 0x80;
pub const OWN: u64 = 0x200;
/// Bit 10 (free for software): the page holds a copy of a file below a `noexec` mount – `mprotect`
/// never makes it executable.
pub const NOEXEC_FILE: u64 = 0x400;
/// Bit 52 (free for software): a page of a file object mapped privately and read-only (`mmap`
/// `MAP_PRIVATE` without `PROT_WRITE`, `filemap::object_same`): shared between processes; before it
/// becomes writable, `mprotect` puts a private copy in its place (`copy_private_file`).
pub const PRIVATE_FILE: u64 = 1 << 52;
pub const NX: u64 = 1 << 63;
const ADDR: u64 = 0x000f_ffff_ffff_f000;

/// Fenster für fest gebundene Benutzerprogramme
pub const USER_LOW: u64 = 0x40_0000;
pub const USER_LOW_END: u64 = 0x1000_0000;
/// Second low window, for Windows programs (docs/archiv/integration/kern-wine.md): Wine's preloader is linked at
/// 0x7d40_0000 and every Windows program expects the shared user data page at 0x7ffe_0000. The kernel
/// takes no memory from this range (mem.rs); it is open only when the firmware map holds nothing but free
/// memory or nothing at all there (see `set_win_window`).
pub const WIN_LOW: u64 = 0x7c00_0000;
pub const WIN_END: u64 = 0x8000_0000;
/// Third low window, for programs that keep their memory below 2 GiB (`MAP_32BIT`: the Android
/// runtime reserves its heap twice there, docs/archiv/integration/ultar-foreign.md). It costs the kernel
/// 1 GiB of memory it never uses, so it is open only on a machine with 4 GiB or more and only when
/// the firmware map holds nothing but free memory there (mem.rs `usable_regions`).
pub const BIG_LOW: u64 = 0x1000_0000;
pub const BIG_END: u64 = 0x5000_0000;
/// Lowest address of the upper user area (below it lies the kernel's identity map).
pub const USER_HIGH: u64 = 0x1000_0000_0000;
/// From here to [`USER_HIGH`] a program with a view of its own may lie as well (`sicht.rs`): Windows programs are
/// bound to addresses above 4 GiB, most of them to 0x1_4000_0000.
pub const HIGH_LOW: u64 = 1 << 32;
/// End of the user half.
pub const USER_TOP: u64 = 0x8000_0000_0000;
static WIN_OK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static FB_IN_WIN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static BIG_OK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static FB_IN_BIG: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether the firmware framebuffer lies in the third low window (it then stays closed).
pub fn fb_in_big_window() -> bool {
    FB_IN_BIG.load(Ordering::Relaxed)
}

/// Open or close the third low window (decided once at start-up from the firmware map).
pub fn set_big_window(open: bool) {
    BIG_OK.store(open, Ordering::Relaxed);
}

/// Whether the third low window is open.
pub fn big_window() -> bool {
    BIG_OK.load(Ordering::Relaxed)
}

/// Megabytes a process can map in one piece below 2 GiB.
pub fn low_piece_mb() -> u64 {
    low_window(false, USER_LOW, USER_LOW).map_or(0, |w| w.1.saturating_sub(w.0.max(USER_LOW))) >> 20
}

/// Megabytes below 2 GiB a program should plan with (`/proc/ultar_low_mb`): the start program of the Android
/// runtime sizes the heap by it. The largest piece – but with less than 4 GiB of memory no more than the first
/// window holds, also where KPTI leaves a program all of them: Android asks for 4 GiB, below that the heap stays
/// small (OFFEN-PLAN 3.22).
pub fn low_room_mb() -> u64 {
    let first = (USER_LOW_END - USER_LOW) >> 20;
    low_piece_mb().min(if crate::mem::large() { u64::MAX } else { first })
}

/// Whether the firmware framebuffer lies in the second low window (it then stays closed).
pub fn fb_in_win_window() -> bool {
    FB_IN_WIN.load(Ordering::Relaxed)
}

/// Open or close the second low window (decided once at start-up from the firmware map).
pub fn set_win_window(open: bool) {
    WIN_OK.store(open, Ordering::Relaxed);
}

/// Whether the second low window is open.
pub fn win_window() -> bool {
    WIN_OK.load(Ordering::Relaxed)
}

/// Serialises changes to the kernel's own table (`map_identity`): two cores must not both fill the
/// same empty entry.
static KMAP: spin::Mutex<()> = spin::Mutex::new(());
static KPML4: AtomicU64 = AtomicU64::new(0);
static NX_OK: AtomicU64 = AtomicU64::new(0);

/// Seite für eine Tabelle: erst aus dem Vorrat, dann aus dem freien Speicher
fn table_page() -> u64 {
    if let Some(p) = frames::pool_page() {
        return p;
    }
    // identity map of the kernel (start-up, device windows): forced, outside every group; panic kept on purpose (K-07): no program reaches here, a kernel that cannot map itself cannot go on
    crate::mem::alloc_page_kernel().expect("kein Speicher für Seitentabellen")
}

pub fn kernel_pml4() -> u64 {
    KPML4.load(Ordering::Relaxed)
}

/// 1:1-Abbildung für [start, end) mit 2-MB-Seiten in der Kern-Tabelle anlegen (Geräte: ohne Zwischenspeicher)
pub fn map_identity(start: u64, end: u64, device: bool) {
    // device or firmware memory the kernel reaches in the second low window: the window closes – a
    // process' own pages there would otherwise stand where the kernel expects the device
    // (not with KPTI: what a program has there hangs in its own view, `sicht.rs`)
    let shared = !crate::kpti::an();
    if shared && start < WIN_END && end > WIN_LOW && win_window() {
        set_win_window(false);
        crate::kprintln!("[speicher] {start:#x}-{end:#x} liegt im Fenster 0x7c000000-0x80000000: Fenster zu");
    }
    // the same for the third low window
    if shared && start < BIG_END && end > BIG_LOW && big_window() {
        set_big_window(false);
        crate::kprintln!("{}", crate::msg::big_window_closes(start, end));
    }
    let _held = KMAP.lock();
    let pml4 = kernel_pml4();
    let mut a = start & !0x1f_ffff;
    let flags = P | W | HUGE | wx::new_mapping() | if device { PCD | PWT } else { 0 };
    while a < end {
        let l4 = &mut tab(pml4)[((a >> 39) & 511) as usize];
        if *l4 & P == 0 {
            *l4 = table_page() | P | W;
        }
        let l3 = &mut tab(*l4)[((a >> 30) & 511) as usize];
        if *l3 & P == 0 {
            *l3 = table_page() | P | W;
        }
        let l2 = &mut tab(*l3)[((a >> 21) & 511) as usize];
        if *l2 & P == 0 {
            *l2 = a | flags;
        }
        a += 0x20_0000;
    }
    flush_all();
}

/// Eigene Tabellen aufbauen und laden. `top` = höchste physische Adresse des Arbeitsspeichers.
///
/// # Safety
/// Once, on the boot core, before other cores, processes or interrupts exist; `top` and `fb` must
/// cover all RAM and the framebuffer the kernel uses (anything else is unmapped after the switch).
// SAFETY: (contract) see `# Safety`; EFER.NXE is set only when CPUID reports NX.
pub unsafe fn init(top: u64, fb: Option<(u64, u64)>) {
    let pml4 = table_page();
    KPML4.store(pml4, Ordering::Relaxed);
    // NX nur, wenn der Prozessor es kann (EFER.NXE)
    if core::arch::x86_64::__cpuid(0x8000_0001).edx & (1 << 20) != 0 {
        let efer = rdmsr(0xC000_0080);
        wrmsr(0xC000_0080, efer | (1 << 11));
        NX_OK.store(1, Ordering::Relaxed);
    }
    map_identity(0, top.max(1 << 32), false);
    if let Some((b, s)) = fb {
        map_identity(b, b + s, false);
        FB_IN_WIN.store(b < WIN_END && b + s > WIN_LOW, Ordering::Relaxed);
        FB_IN_BIG.store(b < BIG_END && b + s > BIG_LOW, Ordering::Relaxed);
    }
    core::arch::asm!("mov cr3, {}", in(reg) pml4);
}

/// Drops this core's cached translations (reloads CR3 with its own value).
pub fn flush_all() {
    let v: u64;
    // SAFETY: writes back the table that is already loaded – no mapping changes, only the TLB empties.
    unsafe {
        core::arch::asm!("mov {}, cr3", out(reg) v);
        core::arch::asm!("mov cr3, {}", in(reg) v);
    }
    // mit KPTI und PCID: die Benutzer-Kennung beim nächsten Rücksprung verwerfen
    crate::kpti::benutzer_tlb_veraltet();
}

pub fn nx() -> u64 {
    if NX_OK.load(Ordering::Relaxed) != 0 {
        NX
    } else {
        0
    }
}

pub use crate::arch::{rdmsr, wrmsr};

// ------------------------------------------------------------------ Adressräume der Prozesse

pub struct AddrSpace {
    pub pml4: u64,
    /// KPTI: die Benutzer-Sicht (`paging/sicht.rs`)
    sicht: sicht::Sicht,
    /// reservierte, noch nicht belegte Bereiche (anonymes mmap): Seiten entstehen erst beim ersten Zugriff
    pub lazy: spin::Mutex<alloc::vec::Vec<(u64, u64, bool, bool)>>,
    /// user pages mapped right now (resident size, without page tables)
    pub resident: AtomicU64,
    /// no reserved range reaches up to or beyond this address (lets `unreserve` skip the search for
    /// a fresh address above everything – the usual case of `mmap` without a fixed address)
    lazy_end: AtomicU64,
    /// index in `lazy` of the range the last page fault hit (`ranges.rs` `reserved_rights`)
    fault_hint: AtomicUsize,
    /// the main stack may grow from the second address down to the first ([`AddrSpace::with_stack`])
    stack: (u64, u64),
    /// shared mappings (`MAP_SHARED` of a memory object, the framebuffer): (start, end, what). Their
    /// pages carry no ownership bit – nothing here frees them; the entry keeps the object alive.
    pub shared: spin::Mutex<alloc::vec::Vec<(u64, u64, crate::memfd::Backing)>>,
    /// several cores in one address space (`mark.rs`)
    smp: mark::Smp,
    /// how large it is and was (`peak.rs`)
    peak: peak::Peak,
}

/// Most reserved ranges (anonymous mappings) of one address space, like Linux' `max_map_count`.
pub const MAX_RANGES: usize = 65530;

mod cow;
mod frames;
mod guard;
pub mod mark;
mod peak;
mod ranges;
mod shared;
mod sicht;
pub mod wx;
pub use cow::{counters as cow_counters, FutexKey, COW};
use frames::tab;
use ranges::low_window;
pub use ranges::only_own_view;
pub use sicht::{kern_tabelle_setzen, tabelle, ADDR_MASK};
pub use guard::{hide as hide_guard, holds as guard_holds, is_guard, reclaim as reclaim_guards, set_guard};

/// Tables of 4-KiB pages that guard pages hold right now.
pub fn guard_tables() -> (u64, u64) {
    (guard::SPLIT.load(Ordering::Relaxed), guard::SKIPPED.load(Ordering::Relaxed))
}

/// Outcome of a page fault in an address space.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// A page was put in place.
    Mapped,
    /// The address lies in no reserved range.
    NotReserved,
    /// The range is reserved but no page could be had (see `heap::last_denial`).
    NoMemory,
}

impl AddrSpace {
    /// Empty address space that shares the kernel's mappings, or has a view of its own (`own`, where the kernel can
    /// give one, and with KPTI always); `None` without memory.
    pub fn new(own: bool) -> Option<AddrSpace> {
        let (p, sicht) = sicht::Sicht::neu(own)?;
        tab(p).copy_from_slice(tab(kernel_pml4()));
        Some(AddrSpace { pml4: p, sicht, lazy: spin::Mutex::new(alloc::vec::Vec::new()), resident: AtomicU64::new(0), lazy_end: AtomicU64::new(0), fault_hint: AtomicUsize::new(0), stack: (0, 0), shared: spin::Mutex::new(alloc::vec::Vec::new()), smp: mark::Smp::default(), peak: peak::Peak::default() })
    }

    /// Eintrag der nächsten Ebene holen; geteilte Kern-Tabellen/2-MB-Seiten werden für den Prozess ersetzt
    /// `pd`: the table below `e` is a page directory (its entries map 2 MiB each) – for which address of
    /// which address space (its top table).
    fn next(e: &mut u64, user: bool, pd: Option<(u64, u64)>) -> Option<u64> {
        if *e & P == 0 {
            *e = crate::mem::alloc_page()? | P | W | U | OWN;
        } else if *e & OWN == 0 {
            let old = *e;
            let n = crate::mem::alloc_page()?;
            // geteilte Kern-Tabelle: Kopie (Kern-Einträge bleiben ohne U)
            let copied = pd.filter(|_| old & HUGE == 0);
            if copied.is_some() {
                // a kernel table of 4-KiB pages (guard pages below kernel stacks) is not shared into
                // the copy: the kernel gives it back once its last guard is gone, the copy keeps the
                // same memory as one 2-MiB page instead (but the stack in use keeps its guard page)
                guard::copy_pd(tab(n), tab(old));
            } else if old & HUGE == 0 {
                tab(n).copy_from_slice(tab(old));
            }
            // 2-MB-Kernseite im Benutzerfenster: entfällt im Prozess
            *e = n | P | W | U | OWN;
            if let Some((top, va)) = copied {
                guard::show_all(tab(n), tab(old), top, va);
            }
        }
        if user {
            *e |= U;
        }
        Some(*e & ADDR)
    }

    /// The entry for the page at `va`, with the tables on the way to it. `None`: no memory for one of them.
    fn leaf(&self, va: u64) -> Option<&'static mut u64> {
        let ix = [((va >> 39) & 511) as usize, ((va >> 30) & 511) as usize, ((va >> 21) & 511) as usize];
        let top = self.top(va);
        let mut t = top;
        for (lvl, &i) in ix.iter().enumerate() {
            let e = &mut tab(t)[i];
            let old = *e;
            // (a kernel table of 4-KiB pages may be one of guard pages; in the user view it holds the entry code)
            let child = Self::next(e, true, (lvl == 1 && top == self.pml4).then_some((top, va)))?;
            // a kernel page or table in the way gave way to an own table: its translation must not stay in
            // this core's TLB (it would keep the new user pages unreachable)
            if old & P != 0 && old & OWN == 0 {
                crate::kpti::invlpg_benutzer(va);
                crate::kpti::benutzer_tlb_veraltet();
            }
            if lvl == 0 {
                self.sicht.mitziehen(top, i, *e);
            }
            t = child;
        }
        Some(&mut tab(t)[(va >> 12) as usize & 511])
    }

    /// The top table that leads to what the program sees at `va` (`sicht.rs`): below the upper user area
    /// with a view of its own that one's, everywhere else the kernel view's.
    fn top(&self, va: u64) -> u64 {
        self.sicht.top(va).unwrap_or(self.pml4)
    }

    /// Die eigene Benutzer-Sicht (0: keine).
    pub fn benutzer_tabelle(&self) -> u64 {
        self.sicht.upml4
    }

    /// Benutzerseite bei `va` (genullt) bereitstellen; liefert die physische Adresse.
    /// `None`: no memory (limit of the group or the machine) – nothing was mapped at `va`.
    /// For a page outside every reserved range (image, heap, stack); [`Self::fault_in`] puts the others in place.
    pub fn map(&self, va: u64, writable: bool, exec: bool) -> Option<u64> {
        let there = self.walk(va).is_some_and(|e| *e & P != 0);
        let pa = self.map_inner(va, writable, exec)?;
        if !there {
            self.peak.loose_page();
        }
        Some(pa)
    }

    fn map_inner(&self, va: u64, writable: bool, exec: bool) -> Option<u64> {
        let e = self.leaf(va)?;
        // (a page of the entry code in the user view: no program's, `ranges::low_window` never gives it away)
        if *e & (P | U) == P {
            return None;
        }
        if *e & P != 0 {
            // (the caller writes into the page: never into one another address space maps too, `cow.rs`)
            if *e & OWN != 0 {
                self.unshare(va, e)?;
            }
            if writable {
                *e |= W;
            }
            if exec {
                *e &= !NX;
            }
            return Some(*e & ADDR);
        }
        let pa = crate::mem::alloc_page()?;
        *e = pa | P | U | OWN | if writable { W } else { 0 } | if exec { 0 } else { nx() };
        self.resident.fetch_add(1, Ordering::Relaxed);
        Some(pa)
    }

    /// Marks the page at `va` as a copy of a `noexec` file (see [`NOEXEC_FILE`]).
    pub fn mark_noexec_file(&self, va: u64) {
        if let Some(e) = self.walk(va) {
            if *e & P != 0 {
                *e |= NOEXEC_FILE;
            }
        }
    }

    /// Whether `mprotect` may give the pages of `[va, va + len)` the rights `w`/`x`: never
    /// executable for a copy of a `noexec` file, and a shared page (a memory object, the
    /// framebuffer) gets no right its mapping did not have. `own`: the shared pages of the range
    /// belong to memory objects this process made itself (`shared.rs` `own_objects`) – such a page
    /// may become executable or writable (a JIT's code heap and the view it is written through),
    /// but never both: an executable shared page is never writable.
    pub fn may_protect(&self, va: u64, len: u64, w: bool, x: bool, own: bool) -> bool {
        let mut a = va;
        while a < va + len {
            if let Some(e) = self.walk(a) {
                let e = *e;
                if e & P != 0 {
                    let shared = e & OWN == 0;
                    if x && e & NOEXEC_FILE != 0 {
                        return false;
                    }
                    if shared && w && x {
                        return false;
                    }
                    if shared && x && e & nx() != 0 && !own && e & PRIVATE_FILE == 0 {
                        return false;
                    }
                    if shared && w && e & W == 0 && !own {
                        return false;
                    }
                }
            }
            a += 4096;
        }
        true
    }

    /// `mprotect` of the mapped page at `va`: exactly writable `w`, executable `x` (readable always –
    /// x86 has no write-only or no-access user page). Nothing for an unmapped page.
    pub fn protect(&self, va: u64, w: bool, x: bool) {
        if let Some(e) = self.walk(va) {
            if *e & P != 0 && *e & U != 0 {
                let old = *e;
                // (a page shared since a `fork` stays read-only here: the write copies it, `cow.rs`)
                let write = if w { Self::write_right(old) } else { 0 };
                *e = (old & !(W | COW | NX)) | write | if x { 0 } else { nx() };
                if (old & W != 0 && write != W) || (old & NX == 0 && !x) {
                    self.went_stale();
                }
                crate::kpti::invlpg_benutzer(va);
            }
        }
    }

    /// Gives the reserved, not yet touched parts of `[va, va + len)` the rights `w`/`x`, so pages
    /// that appear there later get them. `false`: no room for the split ranges – nothing changed.
    pub fn relabel(&self, va: u64, len: u64, w: bool, x: bool) -> bool {
        let end = va + len;
        let parts = {
            let l = self.lazy.lock();
            let n = l.iter().filter(|r| r.0 < end && r.1 > va).count();
            if n == 0 {
                return true;
            }
            // the ranges are split at both ends at most once more, plus the relabelled parts
            if l.len() + n + 2 > MAX_RANGES {
                return false;
            }
            let Some(mut parts) = crate::mem::try_with_capacity::<(u64, u64)>(n) else { return false };
            parts.extend(l.iter().filter(|r| r.0 < end && r.1 > va).map(|r| (r.0.max(va), r.1.min(end))));
            parts
        };
        if !self.unreserve(va, len) {
            return false;
        }
        parts.iter().all(|&(a, b)| self.reserve(a, b - a, w, x))
    }

    pub fn unmap(&self, va: u64) {
        if let Some(e) = self.walk(va) {
            if *e & P != 0 && *e & U != 0 {
                // an own page is freed; a shared one (no ownership bit) only leaves this address space
                // (with threads on other cores it waits for their flush, `mark.rs`)
                let old = core::mem::take(e);
                crate::kpti::invlpg_benutzer(va);
                if old & OWN != 0 {
                    self.peak.page_goes(self.resident.fetch_sub(1, Ordering::Relaxed));
                    self.retire(old & ADDR);
                } else {
                    self.went_stale();
                }
            }
        }
    }

    fn walk(&self, va: u64) -> Option<&'static mut u64> {
        let mut t = self.top(va);
        for sh in [39u64, 30, 21] {
            let e = tab(t)[((va >> sh) & 511) as usize];
            if e & P == 0 || e & OWN == 0 || e & HUGE != 0 {
                return None;
            }
            t = e & ADDR;
        }
        Some(&mut tab(t)[((va >> 12) & 511) as usize])
    }

    /// physische Adresse einer Benutzerseite zum Lesen (Schreiben: `writable_page`, `cow.rs`)
    pub fn translate(&self, va: u64) -> Option<u64> {
        let here = |e: &u64| (*e & (P | U) == P | U).then_some((*e & ADDR) | (va & 0xfff));
        if let Some(pa) = self.walk(va).and_then(|e| here(e)) {
            return Some(pa);
        }
        // Kern greift auf eine reservierte, noch leere Seite zu → jetzt belegen
        if self.reach(va) != Fault::Mapped {
            return None;
        }
        here(self.walk(va)?)
    }

    /// Bereich reservieren (Seiten beim ersten Zugriff). `false`: the address space already holds
    /// [`MAX_RANGES`] ranges or the list cannot grow – nothing was reserved.
    pub fn reserve(&self, va: u64, len: u64, w: bool, x: bool) -> bool {
        let mut l = self.lazy.lock();
        if l.len() >= MAX_RANGES || !crate::mem::try_reserve(&mut l, 1) {
            return false;
        }
        l.push((va, va + len, w, x));
        self.lazy_end.fetch_max(va + len, Ordering::Relaxed);
        self.peak.more(len);
        true
    }

    /// Reservierung (teilweise) aufheben. `false`: a range would have to be split and the list
    /// cannot grow (see `reserve`) – nothing was changed.
    pub fn unreserve(&self, va: u64, len: u64) -> bool {
        let end = va + len;
        let mut l = self.lazy.lock();
        if va >= self.lazy_end.load(Ordering::Relaxed) {
            return true;
        }
        // a range that covers the hole on both sides is split in two: one more entry each
        let splits = l.iter().filter(|r| r.0 < va && r.1 > end).count();
        if splits > 0 && (l.len() + splits > MAX_RANGES || !crate::mem::try_reserve(&mut l, splits)) {
            return false;
        }
        self.peak.less(l.iter().map(|r| r.1.min(end).saturating_sub(r.0.max(va))).sum());
        for i in 0..l.len() {
            let (a, b, w, x) = l[i];
            if a < va && b > end {
                l[i].1 = va;
                l.push((end, b, w, x));
            }
        }
        l.retain_mut(|r| {
            if r.1 <= va || r.0 >= end {
                true
            } else if r.0 < va {
                r.1 = va;
                true
            } else if r.1 > end {
                r.0 = end;
                true
            } else {
                false
            }
        });
        true
    }

    /// Seitenfehler in einem reservierten Bereich: genullte Seite einsetzen
    pub fn fault_in(&self, va: u64) -> Fault {
        match self.reserved_rights(va) {
            Some((w, x)) => match self.map_inner(va & !0xfff, w, x) {
                Some(_) => Fault::Mapped,
                None => Fault::NoMemory,
            },
            None => Fault::NotReserved,
        }
    }

    pub fn activate(&self) {
        assert!(self.sicht.upml4 != 0 || !crate::kpti::an(), "KPTI: Adressraum ohne Benutzer-Sicht");
        guard::show(self.pml4);
        // SAFETY: `pml4` holds the kernel's upper entries (`new`) besides the user pages, so the
        // kernel stays mapped; with KPTI the user view exists (asserted above).
        unsafe { core::arch::asm!("mov cr3, {}", in(reg) self.pml4) };
        // die Benutzer-Kennung (PCID) kann Übersetzungen eines anderen Adressraums halten
        crate::kpti::benutzer_tlb_veraltet();
        crate::kpti::geladen(self.sicht.upml4 != 0);
    }
}

impl Drop for AddrSpace {
    fn drop(&mut self) {
        fn rec(t: u64, lvl: u32) {
            for &e in tab(t).iter() {
                if e & P == 0 || e & OWN == 0 {
                    continue;
                }
                if lvl > 0 {
                    rec(e & ADDR, lvl - 1);
                }
                // (a page another address space maps too stays: `cow.rs`; a table has no other)
                crate::mem::release_page(e & ADDR);
            }
        }
        rec(self.pml4, 3);
        for e in self.sicht.untere() {
            if *e & P != 0 && *e & OWN != 0 {
                rec(*e & ADDR, 2);
                crate::mem::release_page(*e & ADDR);
            }
        }
        self.sicht.freigeben(self.pml4);
        self.free_late();
    }
}
