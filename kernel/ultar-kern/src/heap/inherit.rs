//! What a removed group leaves in tables everybody shares – files in memory with their names – belongs to its
//! parent group from then on. Its ancestors count it anyway, and its slot, one of
//! [`MAX_GROUPS`](crate::groups::MAX_GROUPS), is free again.
//!
//! Until 25.12.2026 each file that a service or a cell left in `/tmp` kept the slot of its removed group for as
//! long as the file was there: a thousand cells, one small file each, and no service had a group to start in.
//!
//! The tables hand over what they hold (`isolation::tmpfs`, `perm::kept`, `filemap`, `bigfile`), under their own
//! lock: an object in a table is alive, so nobody frees it – the only other one who looks at its owner – meanwhile.

use super::{in_emergency, is_small, run_pages, Header, HEADER, MAGIC};
use crate::groups;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::alloc::Layout;
use core::sync::atomic::AtomicUsize;

/// A name in a shared table.
pub fn name(s: &String) {
    room(s.as_ptr(), s.capacity());
}

/// The contents of a file in memory.
pub fn content(d: &Arc<Vec<u8>>) {
    room(d.as_ptr(), d.capacity());
    shared(d);
}

/// The buffer of a string or a vector: `n` elements at `at`.
pub fn room<T>(at: *const T, n: usize) {
    if let Ok(l) = Layout::array::<T>(n) {
        object(at as u64, l);
    }
}

/// What a reference points to.
pub fn shared<T>(a: &Arc<T>) {
    counted(Arc::as_ptr(a));
}

/// What a weak reference points to: its memory stays until the last of them goes, long after the object.
pub fn weak<T>(w: &Weak<T>) {
    // (a new one points nowhere)
    if !Weak::ptr_eq(w, &Weak::new()) {
        counted(Weak::as_ptr(w));
    }
}

/// The memory of a counted object: two counters, then the object (`ArcInner`; were it otherwise, the header looked
/// for would not be there, and nothing happens).
fn counted<T>(at: *const T) {
    if let Ok((l, off)) = Layout::new::<[AtomicUsize; 2]>().extend(Layout::new::<T>()) {
        object(at as u64 - off as u64, l.pad_to_align());
    }
}

/// The live object of this heap at `addr`: if its group was removed, the heir has it now.
fn object(addr: u64, layout: Layout) {
    if layout.size() == 0 {
        return;
    }
    if !in_emergency(addr) && !is_small(layout) {
        crate::mem::inherit_run(addr, run_pages(layout));
        return;
    }
    // SAFETY: small and emergency objects carry a header right in front of the address; the object is alive and
    // only this function changes its header meanwhile (the caller holds the lock of the table it lies in).
    let h = unsafe { &mut *((addr - HEADER as u64) as *mut Header) };
    if h.magic != MAGIC {
        return;
    }
    if let Some(heir) = groups::heir(h.owner) {
        let from = core::mem::replace(&mut h.owner, heir);
        groups::hand_over(from, heir, h.charged);
    }
}
