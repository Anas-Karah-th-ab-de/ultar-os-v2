//! Copy on write: what `fork` shares and how a write takes a page out of the sharing (OFFEN-PLAN 3.16,
//! docs/archiv/integration/kernel-memory-groups.md, "Pages shared after fork").
//!
//! The child of `fork` gets tables of its own over the **same pages**. A page the parent may write
//! loses the right [`W`] in both and carries [`COW`] instead; `mem::share_page` counts who maps it. The
//! first write – a page fault, or the kernel writing for a system call ([`AddrSpace::writable_page`]) –
//! gives the writer a page of its own ([`AddrSpace::break_share`]): a copy, or the page itself when
//! nobody else maps it any more.
//!
//! What holds at any time, and what each path keeps:
//! * an own page with [`W`] is mapped by nobody else (`mem::page_shared` is false);
//! * a right that is taken away is gone on **every** core before somebody relies on it: `fork` waits
//!   for the other cores before the child exists ([`AddrSpace::rights_gone`]), and an address space that
//!   got a copy gives the old page back only after their flush (`mark.rs`, `retire`);
//! * pages without the ownership bit (memory objects, `MAP_SHARED` files, device memory, the
//!   framebuffer) are never copied: the child maps them as the parent does (`shared.rs`).

use super::{nx, tab, AddrSpace, Fault, ADDR, OWN, P, U, W};
use core::sync::atomic::{AtomicU64, Ordering};

/// Bit 53 (free for software): the process may write the page, but another address space may map it as
/// well – the write goes to [`AddrSpace::break_share`]. Never together with [`W`].
pub const COW: u64 = 1 << 53;
/// Pages of the block around a written one that are looked at together ([`AddrSpace::break_share`]).
const AROUND: usize = 16;

/// Since the start: pages copied at a write, blocks taken over because nobody else mapped them any more,
/// pages `fork` copied at once because too many address spaces share them (`/proc/ultar/gruppen`).
static COPIED: AtomicU64 = AtomicU64::new(0);
static TAKEN: AtomicU64 = AtomicU64::new(0);
static AT_ONCE: AtomicU64 = AtomicU64::new(0);

/// (pages copied at a write, writes that found the page alone again, pages `fork` had to copy).
pub fn counters() -> (u64, u64, u64) {
    (COPIED.load(Ordering::Relaxed), TAKEN.load(Ordering::Relaxed), AT_ONCE.load(Ordering::Relaxed))
}

fn own(e: u64) -> bool {
    e & P != 0 && e & OWN != 0
}

impl AddrSpace {
    /// The address space of a child (`fork`): tables of its own, the same pages, copied at the first
    /// write of either side. `None`: no memory for the tables – this side then finds its pages alone again.
    pub fn fork(&self) -> Option<AddrSpace> {
        self.twin(self.own_view())
    }

    /// This address space with a view of its own (`sicht.rs`), made like a child's: the program goes on in it and the
    /// old one ends (`vmplace::own_view_first`).
    pub fn with_own_view(&self) -> Option<AddrSpace> {
        self.twin(true)
    }

    fn twin(&self, own_view: bool) -> Option<AddrSpace> {
        let mut n = AddrSpace::new(own_view)?;
        n.stack = self.stack;
        n.count_as(self);
        {
            let from = self.lazy.lock();
            let mut to = crate::mem::try_with_capacity(from.len())?;
            to.extend_from_slice(&from);
            *n.lazy.lock() = to;
            n.lazy_end.store(self.lazy_end.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        let mut ok = true;
        self.each_own_table(&mut |va, from| ok = ok && n.share_table(va, from));
        // before anybody else can run with these pages: a thread of this process on another core could go
        // on writing a page the child already reads
        (self.rights_gone() && ok && self.fork_shared(&n)).then_some(n)
    }

    /// Calls `f` with every table of 4-KiB pages this address space owns and the address it begins at.
    fn each_own_table(&self, f: &mut dyn FnMut(u64, &mut [u64; 512])) {
        fn rec(t: u64, lvl: u32, base: u64, f: &mut dyn FnMut(u64, &mut [u64; 512])) {
            if lvl == 0 {
                return f(base, tab(t));
            }
            for (i, &e) in tab(t).iter().enumerate().filter(|(_, &e)| own(e)) {
                rec(e & ADDR, lvl - 1, base | ((i as u64) << (12 + 9 * lvl)), f);
            }
        }
        rec(self.pml4, 3, 0, f);
        for (i, &e) in self.sicht.untere().iter().enumerate().filter(|(_, &e)| own(e)) {
            rec(e & ADDR, 2, (i as u64) << 39, f);
        }
    }

    /// The child's part of [`Self::fork`]: maps the own pages of the parent's table `from`, which begins
    /// at `va`. `false`: no memory.
    fn share_table(&self, va: u64, from: &mut [u64; 512]) -> bool {
        let Some(first) = from.iter().position(|&e| own(e)) else { return true };
        let Some(entry) = self.leaf(va | (first as u64) << 12) else { return false };
        let to = tab(entry as *const u64 as u64);
        let mut pages = 0;
        for (e, t) in from.iter_mut().zip(to.iter_mut()).filter(|(e, _)| own(**e)) {
            if crate::mem::share_page(*e & ADDR) {
                if *e & W != 0 {
                    *e = (*e & !W) | COW;
                }
                *t = *e;
            } else {
                let Some(pa) = crate::mem::alloc_copy(*e & ADDR) else { return false };
                *t = alone(*e & !ADDR) | pa;
                AT_ONCE.fetch_add(1, Ordering::Relaxed);
            }
            pages += 1;
        }
        self.resident.fetch_add(pages, Ordering::Relaxed);
        true
    }

    /// A write to the page at `va` that may be shared since a `fork`: this address space gets it for
    /// itself. `NotReserved`: no such page, the write is not allowed. `NoMemory`: no page for the copy.
    pub fn break_share(&self, va: u64) -> Fault {
        let Some(e) = self.walk(va).filter(|e| own(**e) && **e & COW != 0) else { return Fault::NotReserved };
        match self.unshare(va, e) {
            Some(_) => Fault::Mapped,
            None => Fault::NoMemory,
        }
    }

    /// Makes the present own page behind the entry `e` of `va` one that nobody else maps; its frame, or
    /// `None` without memory for a copy (nothing changed). A page the process may write becomes writable.
    pub(super) fn unshare(&self, va: u64, e: &mut u64) -> Option<u64> {
        let old = *e;
        if crate::mem::page_shared(old & ADDR) {
            if let Some(pa) = crate::mem::alloc_copy(old & ADDR) {
                *e = alone(old & !ADDR) | pa;
                crate::kpti::invlpg_benutzer(va);
                COPIED.fetch_add(1, Ordering::Relaxed);
                // (the threads on other cores still read the old page until their flush: it waits for that)
                self.retire(old & ADDR);
                return Some(pa);
            }
            // no page to be had: it may be this one's alone by now
            if crate::mem::page_shared(old & ADDR) {
                return None;
            }
        }
        *e = alone(old);
        crate::kpti::invlpg_benutzer(va);
        if old & COW != 0 {
            self.take_around(va);
        }
        Some(old & ADDR)
    }

    /// The other side of a `fork` let go of the page at `va`, mostly all at once (its `execve` or end):
    /// the pages around it are looked at too, so that the parent does not fault on each of them.
    fn take_around(&self, va: u64) {
        TAKEN.fetch_add(1, Ordering::Relaxed);
        let start = va & !(AROUND as u64 * 4096 - 1);
        let Some(first) = self.walk(start) else { return };
        // (a block of `AROUND` pages lies in one table)
        let at = (start >> 12) as usize & 511;
        let block = &mut tab(first as *const u64 as u64)[at..at + AROUND];
        for (i, e) in block.iter_mut().enumerate() {
            if own(*e) && *e & COW != 0 && !crate::mem::page_shared(*e & ADDR) {
                *e = alone(*e);
                crate::kpti::invlpg_benutzer(start + i as u64 * 4096);
            }
        }
    }

    /// Where the kernel writes for the process at `va`: the frame of a page it may write, put in place or
    /// taken out of the sharing first. `None`: it may not write there, or no memory (`heap::last_denial`).
    pub fn writable_page(&self, va: u64) -> Option<u64> {
        let here = |e: &u64| (*e & (P | U | W) == P | U | W).then_some((*e & ADDR) | (va & 0xfff));
        if let Some(e) = self.walk(va).filter(|e| **e & P != 0) {
            if *e & U != 0 && *e & COW != 0 {
                self.unshare(va, e)?;
            }
            return here(e);
        }
        if self.reach(va) != Fault::Mapped {
            return None;
        }
        here(self.walk(va)?)
    }

    /// Whether the kernel can write all of `[va, va + len)` for the process, with every page of it in place
    /// and its own: before something is taken out of a queue that could not be put back.
    pub fn ready_to_write(&self, va: u64, len: usize) -> bool {
        let Some(end) = va.checked_add(len as u64) else { return false };
        let mut a = va;
        while a < end {
            if self.writable_page(a).is_none() {
                return false;
            }
            a = (a & !0xfff) + 4096;
        }
        true
    }

    /// The right to write an entry gets when the process asks for it (`mprotect`): [`COW`] while another
    /// address space maps the page too.
    pub(super) fn write_right(e: u64) -> u64 {
        if own(e) && crate::mem::page_shared(e & ADDR) {
            COW
        } else {
            W
        }
    }
}

/// The rights of an entry whose page nobody else maps: what was to be copied at a write is writable.
fn alone(e: u64) -> u64 {
    if e & COW != 0 {
        (e & !COW) | W
    } else {
        e
    }
}

/// What a waiting thread and a waking one compare for a futex: the address in its address space – the page
/// behind it may change, a `fork` and the next write put another one there –, or for memory shared between
/// processes the place in memory itself, which they map at different addresses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FutexKey(u64, u64);

impl FutexKey {
    /// One of `n` places for this key.
    pub fn slot(self, n: usize) -> usize {
        ((self.0 >> 4 ^ self.1 >> 2).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize % n
    }
}

impl AddrSpace {
    /// The futex word at `va`: its key and where it lies now. `None`: not the process's memory.
    pub fn futex(&self, va: u64) -> Option<(FutexKey, u64)> {
        let pa = self.translate(va)?;
        let e = *self.walk(va)?;
        let private = e & (OWN | super::PRIVATE_FILE) != 0;
        // (an address space stays where it is while a thread of it waits: the thread's group holds it)
        Some((if private { FutexKey(self as *const AddrSpace as u64, va) } else { FutexKey(0, pa) }, pa))
    }
}

/// Whether an entry lets the process write (now, or after a copy).
pub(super) fn may_write(e: u64) -> bool {
    e & (W | COW) != 0
}

/// Whether an entry lets the process execute.
pub(super) fn may_execute(e: u64) -> bool {
    e & nx() == 0
}
