//! What a program is loaded from: its file whole in memory – or page by page, where the memory for the whole file was
//! refused.
//!
//! A whole file lies in one unbroken run of memory. Under load the free memory falls into pieces: until 26.12.2026 no
//! program of 2 MiB started any more after three minutes (`ENOMEM`), with 700 MiB free.

use super::copy_to;
use crate::fs::{self, Node};
use crate::memfd::MemObj;
use crate::paging::AddrSpace;
use crate::svcdev::{EACCES, ENOENT};
use alloc::borrow::Cow;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub enum Source {
    Whole(Arc<Vec<u8>>),
    /// A program the kernel carries in its own image (`carried.rs`).
    Carried(&'static [u8]),
    /// Read when it is asked for (`bigfile::open_refused`).
    Pages(Arc<MemObj>),
}

/// Bytes copied at a time from [`Source::Pages`].
const PIECE: u64 = 64 << 10;
/// What `#!` and the interpreter behind it are looked for in (`script.rs`).
const HEAD: u64 = 256;

impl Source {
    /// The file at host path `path`; `Err`: the error number of a start that fails.
    pub fn open(path: &str) -> Result<Source, i64> {
        match fs::open(path) {
            Some(Node::File(d)) => Ok(Source::Whole(d)),
            Some(Node::Dev(fs::EIO_NODE)) => {
                // (`/proc/<pid>/exe`: the file behind it)
                let file = crate::procfs::exe_file(path).ok_or(-EACCES)?;
                crate::bigfile::open_refused(&file).map(|f| Source::Pages(f.0)).ok_or(-EACCES)
            }
            Some(_) => Err(-EACCES),
            None => Err(-ENOENT),
        }
    }

    fn len(&self) -> u64 {
        match self {
            Source::Whole(d) => d.len() as u64,
            Source::Carried(d) => d.len() as u64,
            Source::Pages(o) => o.size(),
        }
    }

    /// Whether the file has the `n` bytes from `at` on (numbers from the file: their sum must not wrap).
    pub fn holds(&self, at: u64, n: u64) -> bool {
        at.checked_add(n).is_some_and(|end| end <= self.len())
    }

    /// The `n` bytes from `at` on. `None`: the file does not hold them, or cannot be read.
    pub fn part(&self, at: u64, n: u64) -> Option<Cow<'_, [u8]>> {
        if !self.holds(at, n) {
            return None;
        }
        let range = at as usize..(at + n) as usize;
        match self {
            Source::Whole(d) => d.get(range).map(Cow::Borrowed),
            Source::Carried(d) => d.get(range).map(Cow::Borrowed),
            Source::Pages(o) => o.read(at, n as usize).ok().filter(|b| b.len() as u64 == n).map(Cow::Owned),
        }
    }

    /// The part `at`, `n` as far as the file has it, at most `most` bytes.
    pub fn up_to(&self, at: u64, n: u64, most: u64) -> Option<Cow<'_, [u8]>> {
        let at = at.min(self.len());
        self.part(at, n.min(self.len() - at).min(most))
    }

    /// The first bytes, for the look at a script.
    pub fn head(&self) -> Option<Cow<'_, [u8]>> {
        self.up_to(0, HEAD, HEAD)
    }

    /// Copies the part `at`, `n` to `va` (the caller checked that the program may have it there); `access`: writable,
    /// executable.
    pub fn copy_to(&self, sp: &mut AddrSpace, va: u64, (at, n): (u64, u64), access: (bool, bool)) -> Result<(), &'static str> {
        let paged = matches!(self, Source::Pages(_));
        let mut done = 0;
        loop {
            // (pieces end where a page of the program ends: none is mapped twice)
            let piece = if paged { (PIECE - (va + done) % 4096).min(n - done) } else { n };
            let data = self.part(at + done, piece).ok_or(super::NO_MEMORY)?;
            copy_to(sp, va + done, &data, access.0, access.1)?;
            done += piece;
            if done >= n {
                return Ok(());
            }
        }
    }
}
