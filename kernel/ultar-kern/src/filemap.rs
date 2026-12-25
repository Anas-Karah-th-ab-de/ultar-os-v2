//! Mappings of files (docs/integration/kern-wine.md): while any process maps a file shared, the file has one
//! memory object; every mapping (in any process) maps its pages, so a write through one mapping is seen by
//! every other mapping and by `read`, and `write` reaches the mappings.
//!
//! The file system stores whole files (fs::store_file). The object is written to the file by `msync`,
//! `fsync`, by `munmap` and when its last mapping goes away (also at the end of a process); whoever holds
//! the file open sees the stored bytes, so no close puts back an older copy.
//!
//! An object belongs to the file, not to a path ([`Node`]): it is stored where the file is by then, and
//! nowhere when the file was removed or replaced. Before 24.12.2026 it went by the path of the `open`:
//! the old name came back after a rename, and the mapping of a replaced file was written over the new one.
//!
//! Private read-only mappings (a library's code) share one object as well ([`object_same`]). It is a copy
//! of what the file was: when the file changes, the mappings keep their copy and the file forgets it.

use crate::memfd::MemObj;
use crate::ofile::{Node, OpenFile};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

/// One mapped file: which one, its object, and whether a writable mapping ever existed.
struct Entry {
    node: Arc<Node>,
    obj: Arc<MemObj>,
    /// Somebody mapped it shared: the object holds the file's bytes. Else it is a copy of them.
    shared: bool,
    written: bool,
    /// The file content last found equal to the object (`object_same`): the same bytes of the same
    /// open file are not compared again while they exist.
    checked: Weak<Vec<u8>>,
    /// A file that is not held in memory (`ofile/large.rs`): the pages come from it when they are first
    /// used, and what a mapping changed goes back into it page by page.
    large: Option<Arc<OpenFile>>,
}

static FILES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn of<'a>(l: &'a mut [Entry], node: &Arc<Node>, shared: bool) -> Option<&'a mut Entry> {
    l.iter_mut().find(|e| e.shared == shared && Arc::ptr_eq(&e.node, node))
}

/// The object of the file `node` for a shared mapping (made by `make` if there is none yet). `None`: no
/// memory.
fn shared_with(node: &Arc<Node>, writable: bool, large: Option<&Arc<OpenFile>>, make: impl FnOnce() -> Option<MemObj>) -> Option<Arc<MemObj>> {
    let mut l = FILES.lock();
    if let Some(e) = of(&mut l, node, true) {
        e.written |= writable;
        return Some(e.obj.clone());
    }
    let obj = Arc::new(make()?);
    if !crate::mem::try_reserve(&mut l, 1) {
        return None;
    }
    l.push(Entry { node: node.clone(), obj: obj.clone(), shared: true, written: writable, checked: Weak::new(), large: large.cloned() });
    Some(obj)
}

/// An object that holds a copy of `data`.
fn copy_of(data: &[u8]) -> Option<MemObj> {
    let obj = MemObj::new(false);
    obj.set_size(data.len() as u64).ok()?;
    if !data.is_empty() {
        obj.write(0, data).ok()?;
    }
    Some(obj)
}

/// The object of the file `node` (made from `data`, the file's bytes, if no shared mapping exists yet).
/// `None`: no memory.
pub fn object(node: &Arc<Node>, data: &[u8], writable: bool) -> Option<Arc<MemObj>> {
    shared_with(node, writable, None, || copy_of(data))
}

/// The object of a file that is not held in memory (`of`, its description), as [`object`].
pub fn object_large(of: &Arc<OpenFile>, writable: bool) -> Option<Arc<MemObj>> {
    shared_with(of.node(), writable, Some(of), || large_pages(of))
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

/// The object for a private read-only mapping of the file `node` whose content is `data`: the pages
/// of one object serve every such mapping in every process (a library's code is in memory once, not
/// once per process – G1 16.12.2026: each WebKit process held its own 118 MiB copy of its library).
/// An object already there serves only while its bytes are exactly `data` (the kernel itself may have
/// stored the file anew): `None` then, and the caller makes a private copy as before.
pub fn object_same(node: &Arc<Node>, data: &Arc<Vec<u8>>) -> Option<Arc<MemObj>> {
    let known = of(&mut FILES.lock(), node, false).map(|e| (e.obj.clone(), e.checked.upgrade()));
    let obj = match known {
        Some((obj, Some(seen))) if Arc::ptr_eq(&seen, data) => return Some(obj),
        Some((obj, _)) if same(&obj, data) => obj,
        Some(_) => return None,
        None => {
            let obj = Arc::new(copy_of(data)?);
            let mut l = FILES.lock();
            if !crate::mem::try_reserve(&mut l, 1) {
                return None;
            }
            l.push(Entry { node: node.clone(), obj: obj.clone(), shared: false, written: false, checked: Weak::new(), large: None });
            obj
        }
    };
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

/// The object of the file `node` while it is mapped shared somewhere: it holds the current bytes.
pub fn live(node: &Arc<Node>) -> Option<Arc<MemObj>> {
    of(&mut FILES.lock(), node, true).map(|e| e.obj.clone())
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

/// Stores the file `node` from its object; its open descriptions have the bytes then.
fn store(node: &Node, obj: &MemObj, large: Option<&Arc<OpenFile>>) -> bool {
    match large {
        // (emptied with `O_TRUNC` since, it is a file held in memory)
        Some(of) if of.spooled() => store_large(obj, of),
        _ => content(obj).is_some_and(|bytes| node.store_mapped(bytes, || content(obj))),
    }
}

/// `fsync` of the file `node`: what its mappings changed is stored, too. `None`: nobody maps it writable.
pub fn sync_node(node: &Arc<Node>) -> Option<bool> {
    let (obj, large) = of(&mut FILES.lock(), node, true).filter(|e| e.written).map(|e| (e.obj.clone(), e.large.clone()))?;
    Some(store(node, &obj, large.as_ref()))
}

/// Write the file objects mapped in `[va, va + len)` of the caller to their files (`msync`, `munmap`).
/// `false`: one could not be stored.
pub fn sync_range(va: u64, len: u64) -> bool {
    if FILES.lock().is_empty() {
        return true;
    }
    // the objects are looked up under the process lock, stored without it (the file system may wait
    // for a disk that a driver process serves - that wait needs the process lock, proc::lend)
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
    let mut whole = true;
    for o in objs {
        // (`None`: a memory object of `memfd_create`, not a file)
        let file = FILES.lock().iter().find(|e| Arc::ptr_eq(&e.obj, &o)).map(|e| (e.node.clone(), e.large.clone()));
        if let Some((node, large)) = file {
            whole &= store(&node, &o, large.as_ref());
        }
    }
    whole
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
    type Ended = (Arc<Node>, Arc<MemObj>, bool, Option<Arc<OpenFile>>);
    let ended: Vec<Ended> =
        FILES.lock().iter().filter(|e| e.obj.map_count() == 0).map(|e| (e.node.clone(), e.obj.clone(), e.written, e.large.clone())).collect();
    for (node, obj, written, large) in ended {
        // stored first, forgotten after: in between a `read` of the file still sees the object
        if written {
            store(&node, &obj, large.as_ref());
        }
        forget(|e| Arc::ptr_eq(&e.obj, &obj) && e.obj.map_count() == 0);
    }
}

/// Forgets the entry that `which` finds. (`settle`: mapped again meanwhile, the entry stays, its new last
/// mapping stores it.)
fn forget(which: impl Fn(&Entry) -> bool) {
    let mut l = FILES.lock();
    if let Some(i) = l.iter().position(which) {
        let gone = l.swap_remove(i);
        drop(l);
        // (the last description of a large file may go with it: that stores to the disk)
        drop(gone);
    }
}

/// The file `node` gets other bytes than it had: who has it mapped privately keeps the copy.
fn changes(node: &Arc<Node>) {
    if !FILES.lock().is_empty() {
        forget(|e| !e.shared && Arc::ptr_eq(&e.node, node));
    }
}

/// `write` on a descriptor of a mapped file: the mappings see the bytes too.
pub fn wrote(node: &Arc<Node>, pos: u64, data: &[u8]) {
    changes(node);
    if let Some(o) = live(node) {
        let _ = o.write(pos, data);
    }
}

/// `ftruncate` on a descriptor of a mapped file, or `O_TRUNC`: the object has the new size at once.
pub fn truncated(node: &Arc<Node>, len: u64) {
    changes(node);
    if let Some(o) = live(node) {
        let _ = o.resize(len);
    }
}
