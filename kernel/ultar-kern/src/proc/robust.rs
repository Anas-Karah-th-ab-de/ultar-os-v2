//! The locks a thread still holds when it ends (`set_robust_list`). The C library keeps a list of them in the thread's
//! own memory; each entry lies beside the lock's word, which holds the number of the thread that has it. A word that
//! still names the thread gets a mark, and one who waits for it wakes: the C library gives it the lock and tells it
//! that the holder died (`EOWNERDEAD`). Until 25.12.2026 the call said "done" and nothing happened: the next one waited
//! for ever, also for a lock in memory that several programs share, when one of them was ended.
//!
//! The list is whatever the program left there. Every address goes through the process's own page tables, at most
//! [`MOST`] entries count, and nothing is written but a word that holds the thread's own number.

use super::{futex_wake_for, read_u64, Proc};
use crate::paging::AddrSpace;
use alloc::boxed::Box;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// In a lock's word: somebody waits for it.
const WAITED_FOR: u32 = 1 << 31;
/// In a lock's word: its holder died.
const DIED: u32 = 1 << 30;
/// Most locks looked at, as on Linux.
const MOST: usize = 2048;
/// Length of the list's head: the first entry, the way from an entry to its word, the entry being changed.
pub const HEAD: u64 = 24;

/// The program of the group `tgid` ends: all its threads let go.
pub fn group(ps: &mut [Box<Proc>], tgid: u64) {
    for i in 0..ps.len() {
        if ps[i].tgid == tgid {
            let_go(ps, i);
        }
    }
}

/// The thread at `i` ends: what it holds is let go.
pub fn let_go(ps: &mut [Box<Proc>], i: usize) {
    let head = core::mem::take(&mut ps[i].robust);
    let me = crate::syscall::shown(&ps[i], ps[i].pid) as u32;
    let Some(sp) = ps[i].g.space.clone().filter(|_| head != 0 && me != 0) else { return };
    let at = |nth: u64| read_u64(&sp, head.wrapping_add(8 * nth)).map(|v| if nth == 1 { v } else { v & !1 });
    let (Some(mut entry), Some(way), Some(changed)) = (at(0), at(1), at(2)) else { return };
    for _ in 0..MOST {
        if entry == head {
            break;
        }
        // (read before the word is let go: whoever gets the lock may take it out of the list)
        let next = read_u64(&sp, entry);
        if entry != changed {
            mark(ps, &sp, entry.wrapping_add(way), me, false);
        }
        let Some(next) = next else { break };
        entry = next & !1;
    }
    if changed != 0 {
        mark(ps, &sp, changed.wrapping_add(way), me, true);
    }
}

/// Marks the word at `va` if it names `me`, and wakes one who waits for it. `changed`: the thread was about to take or
/// to give back this lock – one it gave back may have a waiter that was not told yet.
fn mark(ps: &mut [Box<Proc>], sp: &AddrSpace, va: u64, me: u32, changed: bool) {
    // (a page for the word is never refused because the group has used up its memory: others wait for this lock)
    if va & 3 != 0 || crate::heap::undo(|| sp.writable_page(va)).is_none() {
        return;
    }
    let Some((key, pa)) = sp.futex(va) else { return };
    // SAFETY: the process's own page for writing (`writable_page`), the word in it is aligned. Nobody else changes the
    // address space: this core holds its mark (a thread that ends itself), or no thread of it runs any more (the
    // group ends, `end_group`). Programs change the word with atomic instructions too.
    let word = unsafe { AtomicU32::from_ptr(pa as *mut u32) };
    let named = |w: u32| (w & !(WAITED_FOR | DIED) == me).then_some(w & WAITED_FOR | DIED);
    let wake = match word.fetch_update(SeqCst, SeqCst, named) {
        Ok(held) => held & WAITED_FOR != 0,
        Err(held) => changed && held == 0,
    };
    if wake {
        futex_wake_for(ps, key, 1, u32::MAX);
    }
}
