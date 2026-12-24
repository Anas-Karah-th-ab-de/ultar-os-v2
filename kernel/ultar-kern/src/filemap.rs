//! Shared mappings of files (`MAP_SHARED`, docs/archiv/integration/kern-wine.md): while any process maps a file
//! shared, the file has one memory object; every mapping (in any process) maps its pages, so a write
//! through one mapping is seen by every other mapping and by `read`, and `write` reaches the mappings.
//!
//! The file system stores whole files (fs::store_file). The object is written to the file by `msync`,
//! by `munmap` and when its last mapping goes away (also at the end of a process). A process that also
//! holds the file open gets the stored bytes into its descriptors, so their close does not put back
//! an older copy.

use crate::memfd::MemObj;
use crate::ofile::OpenFile;
use crate::proc::{FdKind, Proc};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

/// One mapped file: its path, its object, and whether a writable mapping ever existed.
struct Entry {
    path: String,
    obj: Arc<MemObj>,
    written: bool,
    /// The file content last found equal to the object (`object_same`): the same bytes of the same
    /// open file are not compared again while they exist.
    checked: alloc::sync::Weak<Vec<u8>>,
    /// A file that is not held in memory (`ofile/large.rs`): the pages come from it when they are first
    /// used, and what a mapping changed goes back into it page by page.
    large: Option<Arc<OpenFile>>,
}

static FILES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// The object of the file `path` (made from `data`, the file's bytes, if no mapping exists yet).
/// `None`: no memory.
pub fn object(path: &str, data: &[u8], writable: bool) -> Option<Arc<MemObj>> {
    let mut l = FILES.lock();
    if let Some(e) = l.iter_mut().find(|e| e.path == path) {
        e.written |= writable;
        return Some(e.obj.clone());
    }
    let obj = Arc::new(MemObj::new(false));
    obj.set_size(data.len() as u64).ok()?;
    if !data.is_empty() {
        obj.write(0, data).ok()?;
    }
    if !crate::mem::try_reserve(&mut l, 1) {
        return None;
    }
    l.push(Entry { path: String::from(path), obj: obj.clone(), written: writable, checked: alloc::sync::Weak::new(), large: None });
    Some(obj)
}

/// The object of a file that is not held in memory (`of`, its description), as [`object`].
pub fn object_large(path: &str, of: &Arc<OpenFile>, writable: bool) -> Option<Arc<MemObj>> {
    let mut l = FILES.lock();
    if let Some(e) = l.iter_mut().find(|e| e.path == path) {
        e.written |= writable;
        return Some(e.obj.clone());
    }
    let obj = Arc::new(large_pages(of)?);
    if !crate::mem::try_reserve(&mut l, 1) {
        return None;
    }
    l.push(Entry { path: String::from(path), obj: obj.clone(), written: writable, checked: alloc::sync::Weak::new(), large: Some(of.clone()) });
    Some(obj)
}

/// An object over the pages of the large file `of` as it is now.
pub fn large_pages(of: &Arc<OpenFile>) -> Option<MemObj> {
    let source = of.clone();
    MemObj::from_file(of.len(), alloc::boxed::Box::new(move |first, n| source.pages(first, n)))
}

/// Pages stored at once.
const BACK: usize = 256;

/// Writes the pages of `obj` that have memory back into the large file `of` and stores it.
fn store_large(obj: &MemObj, of: &OpenFile) -> bool {
    let mut next = 0;
    while let Some((first, n)) = obj.present(next, BACK) {
        let pos = first as u64 * 4096;
        match obj.read(pos, n * 4096) {
            Ok(b) if of.put_back(pos, &b) => {}
            _ => {
                crate::kprintln!("[filemap] a mapped large file could not be stored whole");
                return false;
            }
        }
        next = first + n;
    }
    of.sync_spooled() != Some(false)
}

/// The object for a private read-only mapping of the file `path` whose content is `data`: the pages
/// of one object serve every such mapping in every process (a library's code is in memory once, not
/// once per process – G1 16.12.2026: each WebKit process held its own 118 MiB copy of its library).
/// An object already there serves only while its bytes are exactly `data` (the file may have been
/// replaced since): `None` then, and the caller makes a private copy as before.
pub fn object_same(path: &str, data: &Arc<Vec<u8>>) -> Option<Arc<MemObj>> {
    {
        let mut l = FILES.lock();
        if let Some(e) = l.iter_mut().find(|e| e.path == path) {
            if e.checked.upgrade().is_some_and(|c| Arc::ptr_eq(&c, data)) {
                return Some(e.obj.clone());
            }
            let obj = e.obj.clone();
            drop(l);
            if !same(&obj, data) {
                return None;
            }
            let mut l = FILES.lock();
            if let Some(e) = l.iter_mut().find(|e| Arc::ptr_eq(&e.obj, &obj)) {
                e.checked = Arc::downgrade(data);
            }
            return Some(obj);
        }
    }
    let obj = object(path, data, false)?;
    if let Some(e) = FILES.lock().iter_mut().find(|e| Arc::ptr_eq(&e.obj, &obj)) {
        e.checked = Arc::downgrade(data);
    }
    Some(obj)
}

/// Whether `obj` holds exactly `data` (compared a MiB at a time).
fn same(obj: &MemObj, data: &[u8]) -> bool {
    if obj.size() != data.len() as u64 {
        return false;
    }
    const STEP: usize = 1 << 20;
    let mut pos = 0;
    while pos < data.len() {
        let n = STEP.min(data.len() - pos);
        match obj.read(pos as u64, n) {
            Ok(b) if b[..] == data[pos..pos + n] => {}
            _ => return false,
        }
        pos += n;
    }
    true
}

/// The object of `path` while the file is mapped shared somewhere.
pub fn live(path: &str) -> Option<Arc<MemObj>> {
    if FILES.lock().is_empty() {
        return None;
    }
    FILES.lock().iter().find(|e| e.path == path).map(|e| e.obj.clone())
}

/// Whether a file below the directory `at` is mapped.
pub fn mapped_below(at: &str) -> bool {
    let below = alloc::format!("{at}/");
    FILES.lock().iter().any(|e| e.path.starts_with(&below))
}

/// The path of a file object (`None`: `obj` is a memory object of `memfd_create`, not a file).
fn path_of(obj: &Arc<MemObj>) -> Option<(String, Option<Arc<OpenFile>>)> {
    FILES.lock().iter().find(|e| Arc::ptr_eq(&e.obj, obj)).map(|e| (e.path.clone(), e.large.clone()))
}

/// The bytes of a file object as one stored file. `None`: they could not all be read (no
/// memory, a read error of the disk behind it) – then nothing is stored, the file keeps what it
/// had instead of being cut or filled with zeros.
fn content(obj: &MemObj) -> Option<Arc<Vec<u8>>> {
    let size = obj.size() as usize;
    match obj.read(0, size) {
        Ok(b) if b.len() == size => Some(Arc::new(b)),
        _ => {
            crate::kprintln!("[filemap] a mapped file could not be read whole: not stored");
            None
        }
    }
}

/// Write the file objects mapped in `[va, va + len)` of the caller to their files (`msync`, `munmap`); the
/// descriptors of the caller that hold such a file take the stored bytes.
pub fn sync_range(va: u64, len: u64) {
    if FILES.lock().is_empty() {
        return;
    }
    // the objects are looked up under the process lock, stored without it (the file system may wait
    // for a disk that a driver process serves - that wait needs the process lock, proc::lend), and
    // the caller's descriptors learn the stored content under the lock again
    let objs: Vec<Arc<MemObj>> = crate::syscall::with(|p| {
        p.space()
            .shared
            .lock()
            .iter()
            .filter(|r| r.0 < va + len && r.1 > va)
            .filter_map(|r| match &r.2 {
                crate::memfd::Backing::Obj(o, true, _) => Some(o.clone()),
                _ => None,
            })
            .collect()
    })
    .unwrap_or_default();
    for o in objs {
        let Some((path, large)) = path_of(&o) else { continue };
        if let Some(of) = large {
            store_large(&o, &of);
            continue;
        }
        let Some(bytes) = content(&o) else { continue };
        if crate::fs::store_file(&path, bytes.clone()) {
            crate::syscall::with(|p| refresh_fds(p, &path, &bytes));
        }
    }
}

/// Descriptors of `p` on `path` hold the stored bytes and nothing left to store.
fn refresh_fds(p: &mut Proc, path: &str, bytes: &Arc<Vec<u8>>) {
    for d in p.g.fds.iter_mut().flatten() {
        if let FdKind::File { of, path: fp, .. } = &d.kind {
            if fp == path {
                of.stored(bytes.clone());
            }
        }
    }
}

/// Set when a file object lost its last mapping: `settle` stores and forgets it.
static ENDED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A mapping of `obj` went away (`Backing` dropped). With the last mapping a written file object is
/// stored once more and forgotten - not here: this runs under the process lock when a process ends
/// (`proc::end_group` drops the address space), and storing may wait for a disk behind a driver
/// process, a wait that needs that lock (proc::lend). The object stays the file's content (`live`,
/// `read` sees it) until `settle` has stored it.
pub fn unmapped(obj: &Arc<MemObj>) {
    if obj.map_count() == 0 && !FILES.lock().is_empty() {
        ENDED.store(true, core::sync::atomic::Ordering::Release);
    }
}

/// Stores the written file objects that no mapping holds any more and forgets them. Called by the
/// scheduler without the process lock (`proc::bury`) and before the machine is switched off.
pub fn settle() {
    if !ENDED.swap(false, core::sync::atomic::Ordering::AcqRel) {
        return;
    }
    type Ended = (String, Arc<MemObj>, bool, Option<Arc<OpenFile>>);
    let ended: Vec<Ended> =
        FILES.lock().iter().filter(|e| e.obj.map_count() == 0).map(|e| (e.path.clone(), e.obj.clone(), e.written, e.large.clone())).collect();
    for (path, obj, written, large) in ended {
        // stored first, forgotten after: in between a `read` of the path still sees the object
        if let Some(of) = &large {
            if written {
                store_large(&obj, of);
            }
        } else if written {
            if let Some(bytes) = content(&obj) {
                crate::fs::store_file(&path, bytes);
            }
        }
        let mut l = FILES.lock();
        // mapped again meanwhile: the entry stays, its new last mapping stores it
        if let Some(i) = l.iter().position(|e| Arc::ptr_eq(&e.obj, &obj) && e.obj.map_count() == 0) {
            let gone = l.swap_remove(i);
            drop(l);
            // (the last description of a large file may go with it: that stores to the disk)
            drop(gone);
        }
    }
}

/// `write` on a descriptor of a mapped file: the mappings see the bytes too.
pub fn wrote(path: &str, pos: u64, data: &[u8]) {
    if let Some(o) = live(path) {
        let end = pos + data.len() as u64;
        if end > o.size() && o.set_size(end).is_err() {
            return;
        }
        let _ = o.write(pos, data);
    }
}

/// `ftruncate` on a descriptor of a mapped file: the object takes the new size.
pub fn truncated(path: &str, len: u64) {
    if let Some(o) = live(path) {
        let _ = o.set_size(len);
    }
}
