//! Where a new mapping goes (`mmap`, `mremap`): a fixed address, an address wish, `MAP_FIXED_NOREPLACE`,
//! `MAP_32BIT`, or the next free address above the last one, from the bottom again at the end (docs/archiv/integration/kern-wine.md).
//!
//! The user half has three areas (paging.rs): the window for fixed-address programs, the second low
//! window (Wine's preloader, the Windows shared user data page) and the upper user area. Below the
//! upper area lies the kernel's identity map; nothing of a process may go there – unless it has a view of its
//! own (`paging/sicht.rs`): then everything from 4 GiB on is its own as well. It gets one when it insists on an address
//! there ([`own_view_first`]). Where that is not possible, `MAP_FIXED_NOREPLACE`
//! in the identity map answers `ENOMEM` above 4 GiB (as Linux for an address outside the process's address space) and
//! `EEXIST` below: Wine searches a gap in 64-KiB steps while it gets `EEXIST` and gives a gap up on any
//! other error – from 4 GiB up to the upper area that search would take hundreds of millions of steps
//! (a 64-bit program's image base 0x140000000 starts it), below 4 GiB it finds the low windows.

use crate::paging::{self, BIG_END, BIG_LOW, USER_LOW, USER_LOW_END, WIN_END, WIN_LOW};
use crate::proc::{Proc, State, PROCS};
use alloc::sync::Arc;

const EEXIST: i64 = 17;
const ENOMEM: i64 = 12;
const EINVAL: i64 = 22;

const MAP_FIXED: u64 = 0x10;
const MAP_32BIT: u64 = 0x40;
const MAP_FIXED_NOREPLACE: u64 = 0x10_0000;
/// `MAP_32BIT` mappings lie below 2 GiB (as Linux).
const LIMIT_32BIT: u64 = 1 << 31;
/// Steps of the search for a free gap in a low window (Windows programs expect 64 KiB granules).
const GRANULE: u64 = 0x1_0000;

/// Where a new mapping of `len` bytes (page multiple) goes. With `MAP_FIXED` whatever was there is
/// removed; with `MAP_FIXED_NOREPLACE` an occupied range is `EEXIST` (also the kernel's own range).
pub fn place(p: &mut Proc, addr: u64, len: u64, flags: u64) -> Result<u64, i64> {
    if flags & MAP_FIXED != 0 {
        return place_fixed(p, addr, len);
    }
    if flags & MAP_FIXED_NOREPLACE != 0 {
        if addr & 0xfff != 0 {
            return Err(-EINVAL);
        }
        if wish_free(p, addr, len) {
            return Ok(addr);
        }
        return Err(if outside_above_4g(p, addr, len) { -ENOMEM } else { -EEXIST });
    }
    let hint = addr & !0xfff;
    let below = |a: u64| flags & MAP_32BIT == 0 || a + len <= LIMIT_32BIT;
    if hint != 0 && below(hint) && wish_free(p, hint, len) {
        return Ok(hint);
    }
    if flags & MAP_32BIT != 0 {
        return low_gap(p, len)?.ok_or(-ENOMEM);
    }
    // the next free place upwards: a mapping put at an address wish or grown in place by `mremap`
    // may already lie above `mmap_next` – handing that range out again would give two mappings one
    // address (glibc then unmaps the old block and takes the new one with it)
    let (base, next) = (p.g.vm.mmap_base, p.g.vm.mmap_next);
    let top = p.g.vm.stack_top - p.g.vm.stack_room.max(1 << 30) - STACK_GAP;
    let v = if next + len + 4096 <= top && usable(p, next, len) {
        next
    } else {
        // Past the end the search starts again at the bottom, where most is free again. Before, it only
        // ever went up: a program had the 1 to 2 TiB of its mmap area once, and after that much mapping
        // and unmapping (hours for a compositor, seconds for four busy threads) every `mmap` was refused
        // although nothing was mapped (OFFEN-PLAN K-7).
        let gap = p.space().gap(next, top, len)?;
        let gap = if gap.is_none() { p.space().gap(base, top, len)? } else { gap };
        gap.filter(|&v| usable(p, v, len)).ok_or(-ENOMEM)?
    };
    p.g.vm.mmap_next = v + len + 4096;
    Ok(v)
}

/// Before the calling program is given a place: does it insist on an address that only a view of its own has
/// (`paging/sicht.rs`), it gets one, with all that it has mapped so far. Windows programs are bound to addresses above
/// 4 GiB, most of the 64-bit ones to 0x140000000, and share one page at 0x7ffe0000 with the system; Android's runtime needs
/// room below 2 GiB (OFFEN-PLAN 2.22, 2.23). Everybody else keeps the common view: in one of their own the tables change
/// twice in every system call. Only while it is the one task in its address space – Wine asks for its low addresses first
/// of all –, else, or without memory for the tables, [`place`] refuses as before.
pub fn own_view_first(addr: u64, len: u64, flags: u64) {
    if flags & (MAP_FIXED | MAP_FIXED_NOREPLACE) == 0 || !paging::only_own_view(addr, addr.saturating_add(len)) {
        return;
    }
    if !alone() {
        return;
    }
    let moved = crate::syscall::with(|p| {
        if p.space().own_view() {
            return None;
        }
        let new = Arc::new(p.space().with_own_view()?);
        p.g.space = Some(new.clone());
        new.activate();
        Some(new)
    });
    // (the old one goes here, as in `execve`)
    if let Some(new) = moved.flatten() {
        paging::mark::exec(new);
    }
}

/// Whether nobody but the calling thread is at work in its address space: no other thread, no child of a `vfork` (as
/// `posix_spawn` makes one) that has not started its program yet. Only the caller could change that meanwhile.
fn alone() -> bool {
    let (ps, me) = (PROCS.lock(), crate::proc::current());
    let Some(sp) = ps.iter().find(|p| p.pid == me).and_then(|p| p.g.space.as_ref()) else { return false };
    let there = |t: &Proc| t.on_cpu || !matches!(t.state, State::Dead | State::Zombie(_));
    !ps.iter().any(|t| t.pid != me && there(t) && t.g.space.as_ref().is_some_and(|s| Arc::ptr_eq(s, sp)))
}

/// Whether `[addr, addr + len)` reaches above 4 GiB and is no user range at all (the kernel's identity
/// map below the upper user area, or beyond the user half).
fn outside_above_4g(p: &Proc, addr: u64, len: u64) -> bool {
    addr.saturating_add(len) > 1 << 32 && !p.space().user_range(addr, len)
}

/// `MAP_FIXED`: whatever the range held (pages, reservations, shared mappings) is removed.
fn place_fixed(p: &mut Proc, addr: u64, len: u64) -> Result<u64, i64> {
    // outside the user areas the page-table index wraps (non-canonical addresses) or names the
    // kernel's identity map: a mapping there would replace the kernel's own pages in this address space
    if addr & 0xfff != 0 || !p.space().user_range(addr, len) {
        return Err(-EINVAL);
    }
    if !p.space().unreserve(addr, len) {
        return Err(-ENOMEM);
    }
    p.space().unmap_shared(addr, len);
    p.space().unmap_range(addr, addr + len);
    Ok(addr)
}

/// Room kept free below the stack's growth area (as Linux' `stack_guard_gap`, 256 pages): a mapping
/// placed right below it would be written by a stack that runs over its bottom without any fault –
/// the stack would overwrite it silently (stack clash, SECURITY-AUDIT K-09, `stapeltest`). Only
/// `MAP_FIXED` may still go there, as on Linux: the program asked for exactly that address.
pub const STACK_GAP: u64 = 1 << 20;

/// Whether `[va, va + len)` may hold a new mapping without removing anything: a user area, nothing
/// mapped or reserved, not the room the stack grows into nor the gap below it, not the break of the program.
pub fn usable(p: &Proc, va: u64, len: u64) -> bool {
    clear_of(p, (va, len), p.g.brk.limit)
}

/// [`usable`] for an address the program names itself: into the room its break has not taken yet it may go, as on Linux
/// – the break ends there then (`sys_brk`). A program bound to the second low window finds 0x7ffe0000 there.
fn wish_free(p: &Proc, va: u64, len: u64) -> bool {
    clear_of(p, (va, len), p.g.brk.end)
}

fn clear_of(p: &Proc, (va, len): (u64, u64), brk_end: u64) -> bool {
    let end = va.saturating_add(len);
    let stack = (p.g.vm.stack_top - p.g.vm.stack_room - STACK_GAP, p.g.vm.stack_top);
    p.space().user_range(va, len) && !overlaps((va, end), stack) && !overlaps((va, end), (p.g.brk.start, brk_end)) && p.space().range_free(va, len)
}

fn overlaps(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// First free gap of `len` bytes in a low window (all lie below 2 GiB), at a multiple of 64 KiB. The big
/// window comes first when it is open: what asks for `MAP_32BIT` is large (a runtime's heap), and
/// the first window stays free for programs bound to fixed addresses and their break; what fits into neither
/// may lie across both, they are neighbours. The search passes over what is mapped once: with a step of 64 KiB
/// at a time, each looking through all ranges, a program with a few thousand mappings there took milliseconds
/// for each further one (OFFEN-PLAN 3.16).
fn low_gap(p: &Proc, len: u64) -> Result<Option<u64>, i64> {
    let windows = [(BIG_LOW, BIG_END), (USER_LOW, USER_LOW_END), (USER_LOW, BIG_END), (WIN_LOW, WIN_END)];
    for (lo, hi) in windows {
        if len > hi - lo || p.space().low_window(lo, hi).is_none() {
            continue;
        }
        let found = p.space().gap_at(lo, hi, len, GRANULE, 0, (p.g.brk.start, p.g.brk.limit))?;
        if let Some(a) = found.filter(|&a| usable(p, a, len)) {
            return Ok(Some(a));
        }
    }
    Ok(None)
}
