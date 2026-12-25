//! `fsync` and `close`: what was written into an open file is stored.
//!
//! On a writable ext4 the blocks are on the medium before `fsync` returns; in the RAM layer or a tmpfs the
//! data is "durable" only as far as memory is. The disk is written without the process table held (a disk
//! behind a driver process needs that lock, proc::lend).

use super::{Node, OpenFile};
use crate::proc::{Fd, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;

const EIO: i64 = 5;
const EBADF: i64 = 9;
const EINVAL: i64 = 22;

/// `fsync`, `fdatasync`. Pipes and sockets: `EINVAL`.
pub fn fsync(fd: u64) -> i64 {
    enum What {
        File(Arc<OpenFile>),
        /// Nothing of its own to store: names, modes and owners are durable with the journal.
        Entry(Arc<Node>),
        Memory,
    }
    let what = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { of, .. }) => Ok(What::File(of.clone())),
        Some(FdKind::Dir(d)) => Ok(What::Entry(d.node.clone())),
        Some(FdKind::Mem(_, d)) => Ok(d.file.clone().map_or(What::Memory, What::Entry)),
        Some(_) => Err(-EINVAL),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF));
    let done = match what {
        Err(e) => return e,
        Ok(What::Memory) => Ok(()),
        Ok(What::Entry(node)) => entry(&node),
        Ok(What::File(of)) => file(&of),
    };
    done.err().unwrap_or(0)
}

/// `syncfs`: every change so far on the file system the descriptor lies on is on its medium, else `EIO` (until
/// 25.12.2026 it always said yes). What is written into a file that is still open is stored by its `fsync` or `close`.
pub fn syncfs(fd: u64) -> i64 {
    let node = with(|p| {
        p.fd(fd).map(|d| match &d.kind {
            FdKind::File { of, .. } => Some(of.node().clone()),
            FdKind::Dir(d) => Some(d.node.clone()),
            FdKind::Mem(_, d) => d.file.clone(),
            _ => None,
        })
    });
    match node.flatten() {
        Some(node) => node.and_then(|n| entry(&n).err()).unwrap_or(0),
        None => -EBADF,
    }
}

fn entry(node: &Node) -> Result<(), i64> {
    if crate::fs::sync_path(&node.last()) { Ok(()) } else { Err(-EIO) }
}

/// What a mapping changed is part of the file, too (before 24.12.2026 only `msync` stored it).
fn file(of: &OpenFile) -> Result<(), i64> {
    if let Some(Err(e)) = crate::filemap::sync_node(of.node()) {
        return Err(e);
    }
    // a file written to its disk piece by piece: now, not only at close (OFFEN-PLAN 3.9 (b))
    match of.sync_spooled() {
        Some(true) => return Ok(()),
        Some(false) => return Err(-EIO),
        None => {}
    }
    match of.store() {
        Some(Err(e)) => Err(e),
        // (on the medium already, unless its maker need not wait for it)
        Some(Ok(())) if !of.late => Ok(()),
        _ => entry(of.node()),
    }
}

/// What was written into the file at `path` and is not stored yet is stored, if somebody has it open or mapped: the
/// times that are set next would be lost with a later store, which notes its own (`perm/times.rs`). `by`: the caller's
/// own description of it.
pub fn settle(path: &str, by: Option<Arc<OpenFile>>) -> Result<(), i64> {
    let Some(node) = super::node::known(path) else { return Ok(()) };
    if let Some(Err(e)) = crate::filemap::sync_node(&node) {
        return Err(e);
    }
    let Some(of) = by.or_else(|| node.content().map(OpenFile::of)) else { return Ok(()) };
    match of.sync_spooled() {
        Some(true) => Ok(()),
        Some(false) => Err(-EIO),
        None => of.store().unwrap_or(Ok(())),
    }
}

/// The descriptor `f` was closed: a written file is stored by its writers and by the last one that has it
/// open. An error doing so is the result (`EIO`, `ENOSPC`) – the data is then not on the medium, and the
/// caller must know.
pub fn close(mut f: Fd) -> i64 {
    if !matches!(f.kind, FdKind::File { .. }) {
        return 0;
    }
    // (stored here, not again when the descriptor is dropped)
    let FdKind::File { of, write, .. } = core::mem::replace(&mut f.kind, FdKind::Null) else { return 0 };
    drop(f);
    let last = of.last();
    // a file written piece by piece becomes the file now
    if last && !of.finish_spool() {
        return -EIO;
    }
    let stored = if write || last { of.store() } else { None };
    stored.and_then(Result::err).unwrap_or(0)
}
