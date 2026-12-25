//! KASLR: the kernel moves itself to a random place before it does anything else (SECURITY-AUDIT V-01).
//!
//! The firmware loads the kernel image where its allocator puts it – on one machine always the same
//! address. An attacker who knows a kernel bug would know every function and every static. So the first
//! step of `efi_main` copies the whole image (`SizeOfImage`) to pages taken at a random page-aligned
//! (4 KiB) address below 4 GiB (`AllocatePages`, `AllocateAddress`, loader code: the kernel never hands those
//! pages out, `efi::usable`), applies the image's own base relocations (`.reloc`, only
//! `DIR64`) for the distance and continues in the copy. The old copy is wiped once the firmware is gone
//! ([`alte_kopie_loeschen`]): nothing of it, not even data, stays at the predictable address.
//!
//! The low windows of the user half (paging.rs: programs bound to fixed addresses 4–256 MiB, Wine's
//! 0x7c00_0000–0x8000_0000) are never taken, and the big window under 2 GiB (Android runtime,
//! 256 MiB–1.25 GiB) only when nothing else is free – there the window is closed anyway (it opens only
//! with 4 GiB of memory, and with KPTI only when the kernel does not lie there, `kpti::init`). Entropy: one of about 700 000 places (1.25–1.94 GiB and 2–4 GiB in 4-KiB steps, about 19.4 bits;
//! Linux x86-64: 9 bits; until 14.12.2026 2-MiB steps, 10.4 bits, SA-3 N-04), on small machines about
//! 260 000 (18 bits). Nothing in the kernel needs a coarser alignment: no static is aligned above
//! 4 KiB, and W^X (`paging/wx.rs`) splits every 2-MiB block the image touches into 4-KiB pages.
//!
//! Anything that does not fit (no random source, no free slot after 64 tries, a relocation type other
//! than `DIR64`, no relocation table) leaves the kernel where it is and says so in
//! `/proc/ultar/sicherheit` – it never stops the start. The switch `\ultar\kaslr` with `aus` on the
//! start partition keeps the kernel in place (a firmware that does not run loader code it allocated).

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

/// Set in the copy before it runs: the moved kernel does not move again.
#[no_mangle]
static ULTAR_KASLR_VERLEGT: AtomicU8 = AtomicU8::new(0);
/// The old image (start, bytes), wiped after the takeover; set in the copy.
static ALT: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// What happened, for `/proc/ultar/sicherheit`: 0 not tried, 1 moved, 2 switched off, 3 no random
/// source, 4 no free place, 5 image not movable.
static ZUSTAND: AtomicU8 = AtomicU8::new(0);

/// Step of the places: one page (SA-3 N-04; 2 MiB before, 10.4 bits).
const ALIGN: u64 = 4096;
/// Where the copy may go first: above the big window, around Wine's window, below 4 GiB.
const FIRST: [(u64, u64); 2] = [(crate::paging::BIG_END, crate::paging::WIN_LOW), (crate::paging::WIN_END, 1 << 32)];
/// Only when nothing of [`FIRST`] is free (a machine under 4 GiB, where the big window stays closed).
const THEN: [(u64, u64); 1] = [(crate::paging::BIG_LOW, crate::paging::BIG_END)];
const TRIES: usize = 48;
const BS_ALLOCATE_PAGES: usize = 2;
const BS_FREE_PAGES: usize = 3;
const ALLOCATE_ADDRESS: u32 = 2;
const LOADER_CODE: u32 = 1;

extern "C" {
    static __ImageBase: u8;
}

// SAFETY: a type, nothing runs here; whoever calls through it keeps the contract of `efi_main`
type EfiMain = unsafe extern "efiapi" fn(crate::efi::Handle, *mut crate::efi::SystemTable) -> crate::efi::Status;

/// Set when the place came from the time-stamp counter instead of the processor's random source
/// (copied with the image, so the moved kernel knows it too).
static SCHWACH: AtomicU8 = AtomicU8::new(0);

/// A random value: RDRAND, else RDSEED, else – so that a processor without both (or one that keeps
/// failing) still does not leave the kernel at its fixed address (SA-3 N-04) – the jitter of the
/// time-stamp counter, far weaker and said so in `/proc/ultar/sicherheit`.
fn zufall() -> Option<u64> {
    if core::arch::x86_64::__cpuid(1).ecx & (1 << 30) != 0 {
        for _ in 0..32 {
            let mut v = 0u64;
            // SAFETY: the processor reports RDRAND in CPUID.1.ECX[30].
            if unsafe { core::arch::x86_64::_rdrand64_step(&mut v) } == 1 {
                return Some(v);
            }
        }
    }
    // leaf 7 only when the processor has it: beyond the highest basic leaf CPUID answers with another
    // leaf's registers, and RDSEED without the instruction is an invalid-opcode fault
    let leaf7 = core::arch::x86_64::__cpuid(0).eax >= 7;
    if leaf7 && core::arch::x86_64::__cpuid_count(7, 0).ebx & (1 << 18) != 0 {
        for _ in 0..64 {
            let mut v = 0u64;
            // SAFETY: the processor reports RDSEED in CPUID.(7,0).EBX[18].
            if unsafe { core::arch::x86_64::_rdseed64_step(&mut v) } == 1 {
                return Some(v);
            }
        }
    }
    SCHWACH.store(1, Relaxed);
    Some(zeit_zufall())
}

/// 64 bits mixed from 256 readings of the time-stamp counter, each after a serialising CPUID whose
/// duration varies with interrupts, caches and (in a virtual machine) the host. No random source in
/// the strict sense: a few unpredictable bits per reading at best.
fn zeit_zufall() -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    for i in 0..256u64 {
        let _ = core::arch::x86_64::__cpuid(0);
        // SAFETY: RDTSC exists on every x86-64 processor and is not restricted in the firmware phase.
        let t = unsafe { core::arch::x86_64::_rdtsc() };
        // splitmix64 over the running value and the reading
        h = (h ^ t).wrapping_add(i).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    h
}

fn u16_at(p: *const u8, off: usize) -> u16 {
    // SAFETY: (callers) `p + off` lies inside the loaded image's headers or relocation table.
    unsafe { core::ptr::read_unaligned(p.add(off) as *const u16) }
}

fn u32_at(p: *const u8, off: usize) -> u32 {
    // SAFETY: as for `u16_at`.
    unsafe { core::ptr::read_unaligned(p.add(off) as *const u32) }
}

/// Size of the image and its relocation table (RVA, bytes), from the PE headers in memory.
fn kopf(base: *const u8) -> Option<(u64, u32, u32)> {
    if u16_at(base, 0) != 0x5a4d {
        return None;
    }
    let pe = u32_at(base, 0x3c) as usize;
    if pe > 0x1000 || u32_at(base, pe) != 0x4550 {
        return None;
    }
    let opt = pe + 24;
    // PE32+ only; 16 data directories expected, the sixth is the base relocation table
    if u16_at(base, opt) != 0x20b || u32_at(base, opt + 108) < 6 {
        return None;
    }
    let size = u32_at(base, opt + 56) as u64;
    let (rva, len) = (u32_at(base, opt + 112 + 5 * 8), u32_at(base, opt + 112 + 5 * 8 + 4));
    (size > 0 && len >= 8 && (rva as u64).checked_add(len as u64)? <= size).then_some((size, rva, len))
}

/// The `r`-th of the page-aligned slots in `bereiche` (wrapping) where an image of `size` bytes fits whole.
fn platz(bereiche: &[(u64, u64)], size: u64, r: u64) -> Option<u64> {
    let slots = |&(lo, hi): &(u64, u64)| (hi.saturating_sub(lo).saturating_sub(size) / ALIGN) + u64::from(hi >= lo + size);
    let total: u64 = bereiche.iter().map(slots).sum();
    let mut i = r.checked_rem(total)?;
    for b in bereiche {
        let n = slots(b);
        if i < n {
            return Some(b.0 + i * ALIGN);
        }
        i -= n;
    }
    None
}

/// Applies the base relocations of the image at `neu` (a copy of the one at `alt`) for the distance.
/// Returns `false` at a type other than `DIR64`/`ABSOLUTE` or an entry outside the image.
///
/// # Safety
/// `neu` points to `size` writable bytes holding the copy; `alt` to the loaded image.
// SAFETY: (contract) see `# Safety`; every write is checked to lie inside the `size` bytes at `neu`.
unsafe fn relozieren(alt: *const u8, neu: *mut u8, size: u64, rva: u32, len: u32, delta: u64) -> bool {
    let mut at = rva as u64;
    let end = rva as u64 + len as u64;
    while at + 8 <= end {
        let page = u32_at(alt, at as usize) as u64;
        let block = u32_at(alt, at as usize + 4) as u64;
        if block < 8 || at + block > end {
            return false;
        }
        let mut e = at + 8;
        while e + 2 <= at + block {
            let w = u16_at(alt, e as usize);
            let (typ, off) = (w >> 12, (w & 0xfff) as u64);
            match typ {
                0 => {}
                10 if page + off + 8 <= size => {
                    // SAFETY: inside the copy (checked against its size); unaligned 64-bit slot.
                    unsafe {
                        let p = neu.add((page + off) as usize) as *mut u64;
                        core::ptr::write_unaligned(p, core::ptr::read_unaligned(p).wrapping_add(delta));
                    }
                }
                _ => return false,
            }
            e += 2;
        }
        at += block;
    }
    true
}

/// Reserves `pages` pages at a random page-aligned place (first in `FIRST`, then `THEN`) other than `alt`.
/// `Err` carries the state for [`text`].
///
/// # Safety
/// Firmware phase; `st` as the firmware passed it.
// SAFETY: (contract) see `# Safety`; the boot service pointers are transmuted to their UEFI 2.10 signatures.
unsafe fn reservieren(st: *mut crate::efi::SystemTable, alt: u64, size: u64, pages: usize) -> Result<u64, u8> {
    // SAFETY: the boot services table of a firmware-phase system table (caller).
    let bs = |i: usize| unsafe { (*(*st).boot).f[i] };
    // SAFETY: AllocatePages of the boot services table (UEFI 2.10 §7.2), its signature.
    let alloc: extern "efiapi" fn(u32, u32, usize, *mut u64) -> usize = unsafe { core::mem::transmute(bs(BS_ALLOCATE_PAGES)) };
    for bereiche in [&FIRST[..], &THEN[..]] {
        for _ in 0..TRIES {
            let r = zufall().ok_or(3u8)?;
            let Some(mut a) = platz(bereiche, size, r) else { break };
            if a != alt && alloc(ALLOCATE_ADDRESS, LOADER_CODE, pages, &mut a) == 0 {
                return Ok(a);
            }
        }
    }
    Err(4)
}

/// Gives the not yet running copy its own state: moved, where the old image lies, state "on".
///
/// # Safety
/// `delta` is the distance from the running image to a complete, relocated copy that runs nothing yet.
// SAFETY: (contract) see `# Safety`; the statics lie inside the copy at the same offset.
unsafe fn kopie_markieren(delta: u64, alt: u64, size: u64) {
    let in_kopie = |p: *const u8| (p as u64).wrapping_add(delta) as *mut u8;
    // SAFETY: see the contract above.
    unsafe {
        (*(in_kopie(core::ptr::addr_of!(ULTAR_KASLR_VERLEGT) as *const u8) as *const AtomicU8)).store(1, Relaxed);
        let alt_bereich = in_kopie(core::ptr::addr_of!(ALT) as *const u8) as *const [AtomicU64; 2];
        (*alt_bereich)[0].store(alt, Relaxed);
        (*alt_bereich)[1].store(size, Relaxed);
        (*(in_kopie(core::ptr::addr_of!(ZUSTAND) as *const u8) as *const AtomicU8)).store(1, Relaxed);
    }
}

/// Moves the kernel to a random place and continues there: returns only when it stays where it is
/// (already moved, switched off, or not possible); then `efi_main` goes on in this image.
///
/// # Safety
/// The first call of `efi_main`, in the firmware phase, before anything else of the kernel ran;
/// `image`/`st` as the firmware passed them.
// SAFETY: (contract) see `# Safety`; each step below names what it relies on.
pub unsafe fn verlegen(image: crate::efi::Handle, st: *mut crate::efi::SystemTable) -> Option<crate::efi::Status> {
    if ULTAR_KASLR_VERLEGT.load(Relaxed) != 0 {
        return None;
    }
    let mut buf = [0u8; 16];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    if let Some(n) = unsafe { crate::efi::datei_lesen(image, st, "\\ultar\\kaslr", &mut buf) } {
        if buf[..n.min(buf.len())].trim_ascii().eq_ignore_ascii_case(b"aus") {
            ZUSTAND.store(2, Relaxed);
            return None;
        }
    }
    let alt = core::ptr::addr_of!(__ImageBase);
    let Some((size, rva, len)) = kopf(alt) else {
        ZUSTAND.store(5, Relaxed);
        return None;
    };
    let pages = size.div_ceil(4096) as usize;
    // SAFETY: firmware phase (caller).
    let neu = match unsafe { reservieren(st, alt as u64, size, pages) } {
        Ok(a) => a,
        Err(z) => {
            ZUSTAND.store(z, Relaxed);
            return None;
        }
    };
    let ziel = neu as *mut u8;
    // SAFETY: `pages` pages at `neu` are ours (reserved above); the old image is `size` readable bytes.
    unsafe { core::ptr::copy_nonoverlapping(alt, ziel, size as usize) };
    let delta = neu.wrapping_sub(alt as u64);
    // SAFETY: the copy holds `size` bytes; relocations read from the loaded image.
    if !unsafe { relozieren(alt, ziel, size, rva, len, delta) } {
        // SAFETY: FreePages of the boot services table (UEFI 2.10 §7.2), its signature; the pages are ours.
        let free: extern "efiapi" fn(u64, usize) -> usize = unsafe { core::mem::transmute((*(*st).boot).f[BS_FREE_PAGES]) };
        free(neu, pages);
        ZUSTAND.store(5, Relaxed);
        return None;
    }
    // SAFETY: the copy is complete and relocated; nothing runs there yet.
    unsafe { kopie_markieren(delta, alt as u64, size) };
    // serialise before running the bytes just written (cross-modifying code, Intel SDM 3A §8.1.3)
    let _ = core::arch::x86_64::__cpuid(0);
    let main = crate::efi_main as EfiMain as usize as u64;
    // SAFETY: the copy's `efi_main` at the same offset, relocated for its place; loader code is executable.
    let kopie: EfiMain = unsafe { core::mem::transmute(main.wrapping_add(delta) as usize) };
    // SAFETY: `image` and `st` as the firmware passed them, still before ExitBootServices (caller).
    Some(unsafe { kopie(image, st) })
}

/// Wipes the old image after the firmware left (the kernel runs in the copy): no code or data stays
/// at the address the firmware chose.
pub fn alte_kopie_loeschen() {
    let (a, n) = (ALT[0].load(Relaxed), ALT[1].load(Relaxed));
    if a != 0 && n != 0 {
        // SAFETY: the old image's pages (loader code, never given out) lie identity-mapped and writable
        // in the kernel's tables; nothing runs or points there any more (relocated copy).
        unsafe { core::ptr::write_bytes(a as *mut u8, 0, n as usize) };
        ALT[1].store(0, Relaxed);
    }
}

/// The line for `/proc/ultar/sicherheit`.
pub fn text() -> &'static str {
    match ZUSTAND.load(Relaxed) {
        1 if SCHWACH.load(Relaxed) != 0 => "kaslr an (Kernabbild an zufaelliger Stelle unter 4 GiB, 4-KiB-Raster; SCHWACHE Zufallsquelle: Zeitstempel, kein RDRAND/RDSEED)",
        1 => "kaslr an (Kernabbild an zufaelliger Stelle unter 4 GiB, 4-KiB-Raster)",
        2 => "kaslr AUS (Schalter \\ultar\\kaslr)",
        3 => "kaslr AUS (keine Zufallsquelle beim Start)",
        4 => "kaslr AUS (kein freier Platz gefunden)",
        5 => "kaslr AUS (Abbild nicht verschiebbar)",
        _ => "kaslr AUS (nicht versucht)",
    }
}
