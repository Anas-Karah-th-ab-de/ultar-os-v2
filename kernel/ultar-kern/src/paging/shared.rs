//! Shared mappings of an address space (`MAP_SHARED` of a memory object, the framebuffer) and the
//! page moves of `mremap`. Shared pages carry no ownership bit: nothing here frees them; the entry in
//! `AddrSpace::shared` keeps their object alive.

use super::{nx, AddrSpace, OWN, P, U, W};

impl AddrSpace {
    /// Map `frames` (pages this address space does not own) at `va` and remember `what` keeps them alive.
    /// `false`: no memory for a page table or the list – nothing stays mapped.
    pub fn map_shared(&self, va: u64, frames: &[u64], writable: bool, what: crate::memfd::Backing) -> bool {
        self.map_shared_as(va, frames, if writable { W } else { 0 } | nx(), what)
    }

    /// The pages of a file object for a private read-only mapping (`PRIVATE_FILE`), executable when
    /// `exec`: never writable here; `copy_private_file` puts a private copy in place first.
    pub fn map_private_file(&self, va: u64, frames: &[u64], exec: bool, what: crate::memfd::Backing) -> bool {
        self.map_shared_as(va, frames, super::PRIVATE_FILE | if exec { 0 } else { nx() }, what)
    }

    /// Before `[va, va + len)` becomes writable: every page there that is a shared page of a private
    /// file mapping becomes an own page with the same bytes and the same execute right (as Linux's copy
    /// on write, done at once). `false`: no memory – pages copied so far stay copied.
    pub fn copy_private_file(&self, va: u64, len: u64) -> bool {
        let mut a = va;
        while a < va + len {
            let e = self.walk(a).map(|e| *e).unwrap_or(0);
            if e & P != 0 && e & super::OWN == 0 && e & super::PRIVATE_FILE != 0 {
                let from = e & super::ADDR;
                let x = e & super::NX == 0;
                self.unmap(a);
                let Some(to) = self.map_inner(a, false, x) else { return false };
                // SAFETY: `from` is a page of the file object (still held by the mapping's entry) and
                // `to` the own page just made for `a`; both 4 KiB, identity-mapped for the kernel.
                unsafe { core::ptr::copy_nonoverlapping(from as *const u8, to as *mut u8, 4096) };
            }
            a += 4096;
        }
        true
    }

    fn map_shared_as(&self, va: u64, frames: &[u64], rights: u64, what: crate::memfd::Backing) -> bool {
        let end = va + frames.len() as u64 * 4096;
        // write-combining objects: past the caches (PAT entry 1, see `arch::pat_setzen`)
        let wc = matches!(&what, crate::memfd::Backing::Obj(o, ..) if o.write_combining());
        // device registers: uncached (PCD | PWT, PAT entry 3)
        let uc = matches!(&what, crate::memfd::Backing::Pci(m) if m.uncached());
        let cache = if uc { super::PCD | super::PWT } else if wc { super::PWT } else { 0 };
        {
            let mut l = self.shared.lock();
            if !crate::mem::try_reserve(&mut l, 1) {
                return false;
            }
            l.push((va, end, what));
            self.peak.more(end - va);
        }
        for (i, &pa) in frames.iter().enumerate() {
            let a = va + i as u64 * 4096;
            self.unmap(a);
            let Some(e) = self.leaf(a) else {
                self.unmap_shared(va, end - va);
                return false;
            };
            *e = pa | P | U | cache | rights;
        }
        true
    }

    /// Whether every shared mapping that touches `[va, va + len)` maps a memory object the process
    /// `tgid` made itself with `memfd_create` – never a file, the framebuffer, a GPU buffer or an
    /// object that came from another process. `false` when no shared mapping lies there at all.
    pub fn own_objects(&self, va: u64, len: u64, tgid: u64) -> bool {
        let end = va + len;
        let l = self.shared.lock();
        let mut touching = l.iter().filter(|r| r.0 < end && r.1 > va).peekable();
        touching.peek().is_some() && touching.all(|r| r.2.own_object(tgid))
    }

    /// The same, and every such mapping may be written from now on (a read-only mapping of the
    /// process's own object becomes a writable one; `false` under a write seal – nothing changed
    /// that matters: a mapping made writable before the refusal stays counted as writable).
    pub fn own_objects_writable(&self, va: u64, len: u64, tgid: u64) -> bool {
        if !self.own_objects(va, len, tgid) {
            return false;
        }
        let end = va + len;
        let mut l = self.shared.lock();
        l.iter_mut().filter(|r| r.0 < end && r.1 > va).all(|r| r.2.make_writable())
    }

    /// Remove the shared mappings inside `[va, va + len)`: the pages leave the page table, entries that
    /// lie wholly inside are dropped (a partly unmapped entry keeps its object until it is gone entirely).
    pub fn unmap_shared(&self, va: u64, len: u64) {
        let end = va + len;
        let mut l = self.shared.lock();
        if !l.iter().any(|r| r.0 < end && r.1 > va) {
            return;
        }
        for r in l.iter().filter(|r| r.0 < end && r.1 > va) {
            let mut a = r.0.max(va);
            while a < r.1.min(end) {
                self.unmap(a);
                a += 4096;
            }
        }
        // no other core may still reach the pages of an object that is let go here
        self.settle();
        l.retain(|r| {
            let gone = r.0 >= va && r.1 <= end;
            if gone {
                self.peak.less(r.1 - r.0);
            }
            !gone
        });
    }

    /// Take out the shared mapping that starts at `va` and lies in `[va, va + len)` (its pages leave the
    /// page table).
    pub fn take_shared(&self, va: u64, len: u64) -> Option<crate::memfd::Backing> {
        let mut l = self.shared.lock();
        let i = l.iter().position(|r| r.0 == va && r.1 <= va + len)?;
        let (_, end, what) = l.swap_remove(i);
        self.peak.less(end - va);
        drop(l);
        let mut a = va;
        while a < end {
            self.unmap(a);
            a += 4096;
        }
        self.settle();
        Some(what)
    }

    /// Move the own page at `from` (if any) to `to`, where nothing is mapped. `false`: no page table.
    pub fn move_page(&self, from: u64, to: u64) -> bool {
        let Some(e) = self.walk(from) else { return true };
        if *e & P == 0 || *e & OWN == 0 {
            return true;
        }
        let Some(t) = self.leaf(to) else { return false };
        *t = *e;
        *e = 0;
        self.went_stale();
        // in der Kern-Sicht und (KPTI) in der Benutzer-Sicht
        crate::kpti::invlpg_benutzer(from);
        true
    }

    /// Access rights (write, execute) of the reserved range holding `va`.
    pub fn reserved_at(&self, va: u64) -> Option<(bool, bool)> {
        self.reserved_rights(va)
    }

    /// Whether a shared mapping touches `[va, va + len)`.
    pub fn has_shared(&self, va: u64, len: u64) -> bool {
        self.shared.lock().iter().any(|r| r.0 < va + len && r.1 > va)
    }

    /// The child of `fork` maps the same shared pages (they stay shared, as on Linux), each with the
    /// rights it has here. A mapping partly unmapped or partly `mprotect`ed keeps its other pages as they
    /// are: the child used to lose such a mapping entirely (the remainder faulted) or get every page of it
    /// writable when one was (found by sysfuzz, OFFEN-PLAN P4.7).
    pub(super) fn fork_shared(&self, n: &AddrSpace) -> bool {
        let l = self.shared.lock();
        for (a, b, what) in l.iter() {
            {
                let mut to = n.shared.lock();
                if !crate::mem::try_reserve(&mut to, 1) {
                    return false;
                }
                to.push((*a, *b, what.clone()));
            }
            let mut v = *a;
            while v < *b {
                // a page of the object (shared pages carry no ownership bit; an own page mapped over a
                // hole since is copied by `fork` itself)
                if let Some(e) = self.walk(v).map(|e| *e).filter(|e| *e & P != 0 && *e & OWN == 0) {
                    let Some(t) = n.leaf(v) else { return false };
                    *t = e;
                }
                v += 4096;
            }
        }
        true
    }
}
