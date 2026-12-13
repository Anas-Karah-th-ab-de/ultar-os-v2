//! The page-table walk behind `w+x-seiten` in `/proc/ultar/sicherheit` (remediation plan 3.3 / K-04):
//! kernel pages that are writable and executable at once, and executable pages outside the image.

use super::{IMAGE, IMAGE_END};
use crate::paging::{kernel_pml4, tab, ADDR, HUGE, NX, P, U, W};
use core::sync::atomic::Ordering;

/// What [`count`] found.
#[derive(Clone, Copy, Default, Debug)]
pub struct Count {
    /// Kernel pages (4-KiB units) that are writable and executable at once.
    pub wx: u64,
    /// Executable kernel pages outside the kernel image.
    pub foreign_exec: u64,
    /// Top-level tables walked.
    pub tables: u64,
}

/// Walks the page tables in use – the kernel's own, the template of the KPTI user view, and the
/// current address space with its user view – and counts kernel pages (a level on the way without
/// the user bit) that are writable and executable, and executable pages outside the kernel image.
/// The current address space is safe to walk: one thread of it works in the kernel at a time
/// (`mark.rs`), and the kernel's tables do not go away meanwhile (`guard::locked`).
pub fn count() -> Count {
    let mut n = Count::default();
    let kernel = kernel_pml4();
    let cur: u64;
    // SAFETY: reading CR3 has no side effect.
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) cur) };
    let kpti = crate::kpti::an();
    // with KPTI the two views of an address space share an 8-KiB block (kernel view on the even
    // page); without KPTI a top-level table may lie on any page
    let cur = if kpti {
        cur & ADDR & !0x1000
    } else {
        cur & ADDR
    };
    let mut roots = [kernel, crate::kpti::vorlage(), 0, 0];
    if cur != kernel {
        roots[2] = cur;
        roots[3] = if kpti { cur + 0x1000 } else { 0 };
    }
    crate::paging::guard::locked(|| {
        for r in roots.into_iter().filter(|&r| r != 0) {
            n.tables += 1;
            walk(r, 39, 0, [true, true, true], &mut n);
        }
    });
    n
}

/// One level of [`count`]: `[w, x, user]` what the levels above allow.
fn walk(t: u64, sh: u64, va: u64, up: [bool; 3], n: &mut Count) {
    for (i, &e) in tab(t).iter().enumerate() {
        if e & P == 0 {
            continue;
        }
        let va = va | ((i as u64) << sh);
        let [w, x, user] = [
            up[0] && e & W != 0,
            up[1] && e & NX == 0,
            up[2] && e & U != 0,
        ];
        if sh == 12 || (sh < 39 && e & HUGE != 0) {
            let pages = 1u64 << (sh - 12);
            if user {
                continue;
            }
            if w && x {
                n.wx += pages;
            }
            if x && (va < IMAGE.load(Ordering::Relaxed) || va >= IMAGE_END.load(Ordering::Relaxed))
            {
                n.foreign_exec += pages;
            }
        } else {
            walk(e & ADDR, sh - 9, va, [w, x, user], n);
        }
    }
}
