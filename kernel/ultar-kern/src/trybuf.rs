//! Buffers whose size a caller chooses: allocated so that the request can be *refused* (limits of
//! the group, dynamic rules, kernel reserve – see `heap::fallible`) and the system call reports
//! `ENOMEM` instead of the kernel insisting on the memory.

use crate::heap::fallible;

/// A zeroed byte buffer of `n` bytes, or `None` if memory is refused (policy applies).
pub fn try_vec(n: usize) -> Option<alloc::vec::Vec<u8>> {
    let mut v = alloc::vec::Vec::new();
    fallible(|| v.try_reserve_exact(n)).ok()?;
    v.resize(n, 0);
    Some(v)
}

/// An empty vector with room for `n` elements, or `None` if memory is refused.
pub fn try_with_capacity<T>(n: usize) -> Option<alloc::vec::Vec<T>> {
    let mut v = alloc::vec::Vec::new();
    fallible(|| v.try_reserve_exact(n)).ok()?;
    Some(v)
}

/// Make room for `extra` more elements; `false` if memory is refused (the vector is unchanged).
pub fn try_reserve<T>(v: &mut alloc::vec::Vec<T>, extra: usize) -> bool {
    fallible(|| v.try_reserve(extra)).is_ok()
}

/// A copy of `s`, or `None` if memory is refused.
pub fn try_copy(s: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    let mut v = try_with_capacity(s.len())?;
    v.extend_from_slice(s);
    Some(v)
}

/// Whether `n` bytes would be granted now. For lists whose entries are many small objects: those are never
/// refused one by one (`heap.rs`), so a list that may get long asks for all of them first.
pub fn room_for(n: usize) -> bool {
    let g = crate::heap::context();
    match crate::groups::try_charge(g, n as u64) {
        Ok(()) => {
            crate::groups::uncharge(g, n as u64);
            true
        }
        Err(why) => {
            crate::heap::note_denial(why);
            crate::mem::note_refused((n as u64).div_ceil(crate::mem::PAGE));
            false
        }
    }
}

/// A text of unknown length that is written with `write!` and may be refused its memory: then it stays
/// empty, and [`Text::done`] is `None`.
pub struct Text(Option<alloc::string::String>);

impl Text {
    pub fn new() -> Text {
        Text(Some(alloc::string::String::new()))
    }

    /// Bytes written so far.
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |s| s.len())
    }

    pub fn done(self) -> Option<alloc::string::String> {
        self.0
    }
}

impl core::fmt::Write for Text {
    fn write_str(&mut self, t: &str) -> core::fmt::Result {
        let s = self.0.as_mut().ok_or(core::fmt::Error)?;
        if fallible(|| s.try_reserve(t.len())).is_err() {
            self.0 = None;
            return Err(core::fmt::Error);
        }
        s.push_str(t);
        Ok(())
    }
}
