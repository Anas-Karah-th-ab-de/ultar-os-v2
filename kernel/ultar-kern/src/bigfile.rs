//! Large read-only files of a disk (language models are tens of gigabytes): opened as a sparse
//! memory object whose pages are read from the disk when they are first read or mapped, instead
//! of the whole file being read into kernel memory at `open`. A program that maps such a file
//! shares these pages – the file is in memory once.
//!
//! Applies to files from [`MIN_BYTES`] on that are opened for reading only, on every disk file system:
//! ext4 by its extents, a FAT or exFAT that is written by its clusters, one that is not and NTFS by name and
//! offset (OFFEN-PLAN 9.10a; before 23.12.2026 those were read whole into memory, at most 2 GiB) – and to a
//! smaller one when there is no memory for all of it at once ([`open_refused`]).
//!
//! Who has a file open reads what it was when it was opened, also after it was replaced or removed: its
//! blocks go to nobody else before the last reader is done (`ext4/hold.rs`, `reading.rs` of `ultar-fatw`).

use crate::memfd::MemObj;
use crate::ofile::Node;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

/// From this size on a file is not read as a whole.
pub const MIN_BYTES: u64 = 64 << 20;
const PAGE: u64 = 4096;
/// Bytes read under one hold of the file systems' lock at most.
const PIECE: usize = 1 << 20;

/// The open large files by host path: a second `open` shares the pages already read.
static OPEN: Mutex<BTreeMap<String, Weak<MemObj>>> = Mutex::new(BTreeMap::new());

/// Reads `pages` file pages from page `first` on; parts the file has no blocks for are zero. `block`: bytes
/// of a block, a part of a page.
pub fn read(mount: usize, (runs, block): (&[(u64, u64, u64)], u64), first: u64, pages: usize) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_vec(pages * PAGE as usize)?;
    let per = PAGE / block;
    let (first, end) = (first * per, (first + pages as u64) * per);
    for &(file_block, disk_block, len) in runs.iter().filter(|r| r.0 < end && r.0 + r.2 > first) {
        let (mut from, to) = (file_block.max(first), (file_block + len).min(end));
        while from < to {
            // whoever opens or asks for a file meanwhile goes first, before every piece (`fs_turns.rs`)
            crate::fs::give_way();
            let (piece, data) = crate::fs::one_piece(mount, PIECE, |size| {
                let piece = (to - from).min(size as u64 / block);
                (piece, crate::fs::with_ext4(mount, |x| x.blocks(disk_block + (from - file_block), piece)))
            });
            let data = data??;
            let at = ((from - first) * block) as usize;
            let n = data.len().min(out.len() - at);
            out[at..at + n].copy_from_slice(&data[..n]);
            from += piece;
        }
    }
    Some(out)
}

/// Like [`read`] for the file `rel` of a FAT, exFAT or NTFS mount.
fn foreign(mount: usize, rel: &str, first: u64, pages: usize) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_vec(pages * PAGE as usize)?;
    // (bytes behind the end stay zero)
    crate::fs::foreign_read(mount, rel, first * PAGE, &mut out)?;
    Some(out)
}

/// Like [`read`] for a file of a FAT or exFAT that is written.
fn held_pages(mount: usize, held: &ultar_fatw::Reading, first: u64, pages: usize) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_vec(pages * PAGE as usize)?;
    crate::fs::held_read(mount, held, first * PAGE, &mut out)?;
    Some(out)
}

/// The memory object for the large file at host path `path`, and which file that is; `None`: not such
/// a file (the caller opens it the ordinary way). The file counts as open as long as the object is there,
/// also when only a mapping holds it.
pub fn open(path: &str) -> Option<(Arc<MemObj>, Arc<Node>)> {
    open_from(path, MIN_BYTES)
}

/// The same for a file of any size whose content was refused its memory: read page by page it needs none of its
/// own size. A reader in a small group, or on a machine whose free memory lay in pieces, got `ENOMEM` for a file of
/// 16 MiB (CI 25.12.2026, OFFEN-PLAN 11.23 b). `None`: nothing was refused, or somebody has the file open – its bytes
/// are in memory then, and the disk may hold older ones.
pub fn open_refused(path: &str) -> Option<(Arc<MemObj>, Arc<Node>)> {
    if crate::heap::last_denial().is_none() || crate::ofile::is_open(path) {
        return None;
    }
    let found = open_from(path, 1)?;
    crate::heap::take_refused();
    Some(found)
}

fn open_from(path: &str, least: u64) -> Option<(Arc<MemObj>, Arc<Node>)> {
    if crate::fs::ram_has(path) {
        return None;
    }
    let known = OPEN.lock().get(path).and_then(Weak::upgrade);
    if let Some(obj) = known {
        return Some((obj, crate::ofile::node_at(path)?));
    }
    // the object keeps the file "open" for `umount`: also when only a mapping holds the object
    let mut node = None;
    let mut keep = || {
        node = crate::ofile::node_at(path);
        node.clone()
    };
    let obj = match crate::fs::ext4_at(path) {
        Some((mount, rel)) => {
            let l = crate::fs::with_ext4(mount, |x| x.layout(&rel, least))??;
            let (size, file) = (l.size, keep()?);
            let pages_of = move |first, pages| {
                // (all of the layout moves in: its hold lives as long as the object, and so does the file)
                let (l, _) = (&l, &file);
                read(mount, (&l.runs, l.block), first, pages)
            };
            MemObj::from_source(size, alloc::boxed::Box::new(pages_of))?
        }
        None if crate::fs::rw_target(path).is_some() => {
            let (mount, held) = crate::fs::held_open(path).filter(|h| h.1.size() >= least)?;
            let (bytes, file) = (held.size(), keep()?);
            let pages_of = move |first, pages| {
                let _ = &file;
                held_pages(mount, &held, first, pages)
            };
            MemObj::from_source(bytes, alloc::boxed::Box::new(pages_of))?
        }
        None => {
            let (mount, rel, size) = crate::fs::foreign_file(path).filter(|f| f.2 >= least)?;
            let file = keep()?;
            let pages_of = move |first, pages| {
                let _ = &file;
                foreign(mount, &rel, first, pages)
            };
            MemObj::from_source(size, alloc::boxed::Box::new(pages_of))?
        }
    };
    // the kernel's, not the caller's group's: the list below keeps its place in memory after the last reader is gone
    let obj = crate::heap::kernel(|| Arc::new(obj));
    let mut open = OPEN.lock();
    open.retain(|_, o| o.strong_count() > 0);
    // shared table: its nodes belong to the kernel, not to the caller's group (OFFEN-PLAN 3.24)
    crate::heap::kernel(|| open.insert(String::from(path), Arc::downgrade(&obj)));
    Some((obj, node?))
}

/// The large files open now (`groups/reclaim.rs`); as many as there is memory for the list.
pub fn open_now() -> Vec<Arc<MemObj>> {
    let open = OPEN.lock();
    let mut out = Vec::new();
    if crate::mem::try_reserve(&mut out, open.len()) {
        out.extend(open.values().filter_map(Weak::upgrade));
    }
    out
}

/// The file at host path `path` got new content on its disk, or is there no more: the next `open` looks
/// anew (who has it open keeps reading the blocks it had).
pub fn forget(path: &str) {
    OPEN.lock().remove(path);
}

/// The directory at host path `at` was moved or removed: like [`forget`] for every file below it.
pub fn forget_below(at: &str) {
    let below = alloc::format!("{at}/");
    OPEN.lock().retain(|p, _| !p.starts_with(&below));
}
