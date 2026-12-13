//! The firmware's runtime code under W^X (remediation plan 3.3 / K-04).
//!
//! UEFI runtime services (`ResetSystem`, `GetVariable`, `SetVariable`) run from memory of type 5
//! (runtime services code). Such a region holds whole PE images: code and the images' own data.
//! The firmware's memory attributes table (MAT, UEFI 2.10 §4.6.4) says which pages are code
//! (`EFI_MEMORY_RO`) and which are data (`EFI_MEMORY_XP`). The kernel keeps every such page not
//! executable and opens the code only for the time of a runtime call ([`call`]):
//! - code by the MAT: read-only; executable only during a call (never writable);
//! - data by the MAT: writable, never executable;
//! - a page the MAT does not describe (or no MAT at all): writable, and executable only during a
//!   call – the one bounded exception to W^X, counted in `/proc/ultar/sicherheit`.

use super::{set_kind, set_page, Kind};
use crate::efi::{Guid, SystemTable};
use crate::paging::{NX, P, W};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// `EFI_MEMORY_ATTRIBUTES_TABLE_GUID`.
const MAT_GUID: Guid = Guid(
    0xdcfa911d,
    0x26eb,
    0x469f,
    [0xa2, 0x20, 0x38, 0xb7, 0xdc, 0x46, 0x12, 0x20],
);
/// `EFI_MEMORY_XP` and `EFI_MEMORY_RO`.
const XP: u64 = 0x4000;
const RO: u64 = 0x2_0000;
/// The most MAT entries kept (OVMF: a few dozen).
const MAX_MAT: usize = 256;
const PAGE: u64 = 4096;

/// A copy of the MAT, taken while the firmware still owns its memory: (start, end, attributes).
struct Mat {
    n: usize,
    e: [(u64, u64, u64); MAX_MAT],
    /// The table's version (0: none found or not understood).
    version: u32,
}

/// What a page of runtime code is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Code,
    Data,
    Unknown,
}

impl Mat {
    fn class(&self, pa: u64) -> Class {
        match self.e[..self.n]
            .iter()
            .find(|&&(s, e, _)| pa >= s && pa < e)
        {
            Some(&(_, _, a)) if a & XP != 0 => Class::Data,
            Some(&(_, _, a)) if a & RO != 0 => Class::Code,
            _ => Class::Unknown,
        }
    }
}

static MAT: spin::Mutex<Mat> = spin::Mutex::new(Mat {
    n: 0,
    e: [(0, 0, 0); MAX_MAT],
    version: 0,
});
/// Runs of runtime code to open for a call: (start, end, writable too – not described by the MAT).
static RUNS: spin::Mutex<alloc::vec::Vec<(u64, u64, bool)>> =
    spin::Mutex::new(alloc::vec::Vec::new());
/// Pages by class, and the calls made.
static CODE: AtomicU64 = AtomicU64::new(0);
static DATA: AtomicU64 = AtomicU64::new(0);
static UNKNOWN: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);

/// Copies the firmware's MAT (firmware phase, before `ExitBootServices`: the table may lie in
/// memory the kernel takes over afterwards).
///
/// # Safety
/// `st` is the system table the firmware passed; boot services still run.
// SAFETY: the caller's duty above; reads stay within the configuration table and the MAT's entries.
pub unsafe fn read_mat(st: *mut SystemTable) {
    let mut m = MAT.lock();
    // SAFETY: the configuration table holds `n_config` entries (UEFI 2.10 §4.3).
    let tables = unsafe { core::slice::from_raw_parts((*st).config, (*st).n_config) };
    let Some(t) = tables
        .iter()
        .find(|c| c.guid == MAT_GUID)
        .map(|c| c.table as u64)
    else {
        return;
    };
    let r32 = |a: u64| core::ptr::read_unaligned(a as *const u32);
    let r64 = |a: u64| core::ptr::read_unaligned(a as *const u64);
    let (version, n, size) = (r32(t), r32(t + 4) as usize, r32(t + 8) as u64);
    if !(1..=2).contains(&version) || n > MAX_MAT || size < 40 {
        return;
    }
    for i in 0..n {
        let d = t + 16 + i as u64 * size;
        let (start, pages, attr) = (r64(d + 8), r64(d + 24), r64(d + 32));
        m.e[i] = (start, start + pages * PAGE, attr);
    }
    m.n = n;
    m.version = version;
}

/// Gives the runtime code its rights outside a call (see the module) and notes what [`call`]
/// opens. `runtime_code`: the regions of type 5 from the memory map (start, end).
pub fn setup(runtime_code: &[(u64, u64)]) {
    let mat = MAT.lock();
    let mut runs = RUNS.lock();
    for &(s, e) in runtime_code.iter().filter(|r| r.1 > r.0) {
        let mut a = s & !(PAGE - 1);
        while a < e {
            let class = mat.class(a);
            let (kind, counter) = match class {
                Class::Code => (Kind::ReadOnly, &CODE),
                Class::Data => (Kind::Writable, &DATA),
                Class::Unknown => (Kind::Writable, &UNKNOWN),
            };
            if !set_kind(a, kind) {
                crate::kprintln!("{}", crate::msg::firmware_unmapped(a));
            }
            counter.fetch_add(1, Relaxed);
            if class != Class::Data {
                note(&mut runs, a, class == Class::Unknown);
            }
            a += PAGE;
        }
    }
    drop((mat, runs));
    crate::paging::flush_all();
    crate::kprintln!("{}", text());
}

/// Adds the page at `a` to the runs [`call`] opens.
fn note(runs: &mut alloc::vec::Vec<(u64, u64, bool)>, a: u64, writable: bool) {
    if let Some(r) = runs.last_mut().filter(|r| r.1 == a && r.2 == writable) {
        r.1 = a + PAGE;
    } else if crate::heap::kernel(|| runs.try_reserve(1)).is_ok() {
        runs.push((a, a + PAGE, writable));
    } else {
        crate::kprintln!("{}", crate::msg::firmware_unmapped(a));
    }
}

/// Runs the runtime call `f` with the firmware's code executable, and closes it again afterwards
/// (on every core). Called with interrupts off and the kernel's page table loaded (`efi.rs`). A
/// call while another one is open on this core (a fault inside the firmware) runs as it is.
pub fn call<R>(f: impl FnOnce() -> R) -> R {
    let Some(runs) = RUNS.try_lock() else {
        return f();
    };
    open(&runs, true);
    CALLS.fetch_add(1, Relaxed);
    let r = f();
    open(&runs, false);
    // the other cores drop any translation they may hold
    crate::apic::ask_tlb_flush();
    r
}

fn open(runs: &[(u64, u64, bool)], open: bool) {
    for &(s, e, writable) in runs {
        let bits = match (open, writable) {
            (true, false) => P,
            (true, true) => P | W,
            (false, false) => P | NX,
            (false, true) => P | W | NX,
        };
        for a in (s..e).step_by(PAGE as usize) {
            set_page(a, bits);
        }
    }
}

/// The line for `/proc/ultar/sicherheit`.
pub fn text() -> alloc::string::String {
    let version = MAT.lock().version;
    crate::msg::firmware_state(
        version,
        CODE.load(Relaxed),
        DATA.load(Relaxed),
        UNKNOWN.load(Relaxed),
        CALLS.load(Relaxed),
    )
}
