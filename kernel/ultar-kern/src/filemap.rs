//! Mappings of files (docs/archiv/integration/kern-wine.md): while any process maps a file shared, the file has one
//! memory object; every mapping (in any process) maps its pages, so a write through one mapping is seen by
//! every other mapping and by `read`, and `write` reaches the mappings.
//!
//! The file system stores whole files (fs::store_file). The object is written to the file by `msync`,
//! `fsync`, by `munmap` and when its last mapping goes away (also at the end of a process); whoever holds
//! the file open sees the stored bytes, so no close puts back an older copy.
//!
//! The object of a mapped file holds everything: what the mappings changed, and what descriptors wrote, both at once
//! under the lock of the open file's content ([`wrote`], [`truncated`]). So while somebody may still change it through a
//! mapping, the file is stored from the object alone, by one processor at a time ([`turn`]), and once more if a
//! descriptor changed it meanwhile ([`store`]). Until 25.12.2026 the last close stored the descriptor's bytes beside
//! it: the two passed each other, and a file written through a mapping kept what it was before – `ftruncate`, `mmap`,
//! write, exit, the way linkers write their output, left zeros now and then (`forktest`).
//!
//! An object belongs to the file, not to a path ([`Node`]): it is stored where the file is by then, and
//! nowhere when the file was removed or replaced. Before 24.12.2026 it went by the path of the `open`:
//! the old name came back after a rename, and the mapping of a replaced file was written over the new one.
//!
//! Private read-only mappings (a library's code) share one object as well ([`object_same`]). It is a copy
//! of what the file was: when the file changes, the mappings keep their copy and the file forgets it.

use crate::memfd::{Backing, MemObj};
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
    /// A mapping could change it since a store began that no such mapping lived through: set with the mapping, not
    /// when it goes – a processor that looked between the two forgot the object, and what was written was lost.
    written: bool,
    /// A processor stores it now ([`turn`]).
    storing: bool,
    /// How many times descriptors changed it ([`wrote`], [`truncated`]).
    changed: u64,
    /// The file content last found equal to the object (`object_same`): the same bytes of the same
    /// open file are not compared again while they exist.
    checked: Weak<Vec<u8>>,
    /// A file that is not held in memory (`ofile/large.rs`): the pages come from it when they are first
    /// used, and what a mapping changed goes back into it page by page.
    large: Option<Arc<OpenFile>>,
}

/// Order of the locks: the content of an open file (`ofile.rs`), then this one, then the pages of an object.
static FILES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

const EIO: i64 = 5;

fn of<'a>(l: &'a mut [Entry], node: &Arc<Node>, shared: bool) -> Option<&'a mut Entry> {
    l.iter_mut().find(|e| e.shared == shared && Arc::ptr_eq(&e.node, node))
}

/// A new entry for `obj`; `false`: no memory for the table.
fn enter(l: &mut Vec<Entry>, node: &Arc<Node>, obj: &Arc<MemObj>, (shared, written): (bool, bool), large: Option<&Arc<OpenFile>>) -> bool {
    if !crate::heap::kernel(|| crate::mem::try_reserve(l, 1)) {
        return false;
    }
    l.push(Entry { node: node.clone(), obj: obj.clone(), shared, written, storing: false, changed: 0, checked: Weak::new(), large: large.cloned() });
    true
}

/// A shared mapping of the file `node` from `off` on (its object made by `make` if there is none yet). It counts
/// before the table is free again: else [`done`] forgot the object between the two, and what the new mapping wrote
/// was stored by nobody. `None`: no memory.
fn shared_with(node: &Arc<Node>, (writable, off): (bool, u64), large: Option<&Arc<OpenFile>>, make: impl FnOnce() -> Option<MemObj>) -> Option<Backing> {
    let mut l = FILES.lock();
    if let Some(e) = of(&mut l, node, true) {
        e.written |= writable;
        return Some(Backing::of(e.obj.clone(), writable, off));
    }
    let obj = Arc::new(make()?);
    enter(&mut l, node, &obj, (true, writable), large).then(|| Backing::of(obj, writable, off))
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

/// A shared mapping, writable or not and from some offset on (`how`), of the open file `of`. `None`: no memory.
pub fn object(of: &OpenFile, how: (bool, u64)) -> Option<Backing> {
    // (under the content's lock: a write between the copy and the entry would be missing in the object)
    of.look(|data| shared_with(of.node(), how, None, || copy_of(data)))
}

/// The same of a file that is not held in memory.
pub fn object_large(of: &Arc<OpenFile>, how: (bool, u64)) -> Option<Backing> {
    // (made before the table is locked: it asks the content, whose lock comes first everywhere)
    let made = large_pages(of)?;
    shared_with(of.node(), how, Some(of), || Some(made))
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
    loop {
        // (what a descriptor writes meanwhile is in both or in none)
        let _one = of.node().hold_bytes();
        let Some((first, n)) = obj.present(next, BACK) else { break };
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
            if !enter(&mut l, node, &obj, (false, false), None) {
                return None;
            }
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

/// A mapped file that this processor stores now.
struct Job {
    node: Arc<Node>,
    obj: Arc<MemObj>,
    large: Option<Arc<OpenFile>>,
    /// A mapping may have changed it since the last store.
    written: bool,
}

enum Turn {
    /// There is no such file.
    None,
    /// Another processor stores it.
    Busy,
    Mine(Job),
}

/// This processor's turn to store the file `which` finds: one at a time, or older bytes were stored over newer ones.
/// It ends with [`done`].
fn turn(which: impl Fn(&Entry) -> bool) -> Turn {
    let mut l = FILES.lock();
    let Some(e) = l.iter_mut().find(|e| which(e)) else { return Turn::None };
    if e.storing {
        return Turn::Busy;
    }
    e.storing = true;
    let written = core::mem::replace(&mut e.written, e.obj.writable_now());
    Turn::Mine(Job { node: e.node.clone(), obj: e.obj.clone(), large: e.large.clone(), written })
}

/// The turn is over. Without a mapping the object is forgotten, unless one came, changed it and went meanwhile: then
/// the scheduler stores it again.
fn done(obj: &Arc<MemObj>) {
    let mut l = FILES.lock();
    let Some(i) = l.iter().position(|e| Arc::ptr_eq(&e.obj, obj)) else { return };
    l[i].storing = false;
    if l[i].obj.map_count() != 0 {
        return;
    }
    if l[i].written {
        ENDED.store(true, core::sync::atomic::Ordering::Release);
        return;
    }
    let gone = l.swap_remove(i);
    drop(l);
    // (the last description of a large file may go with it: that stores to the disk)
    drop(gone);
}

/// How many times descriptors changed the object; `None`: it is no file any more.
fn changes_of(obj: &Arc<MemObj>) -> Option<u64> {
    FILES.lock().iter().find(|e| Arc::ptr_eq(&e.obj, obj)).map(|e| e.changed)
}

/// A file that descriptors change without a pause is stored this many times at most; the descriptors store it then.
const TRIES: usize = 8;

/// Stores a file from its object; its open descriptions have the bytes then.
fn store(j: &Job) -> Result<(), i64> {
    // (emptied with `O_TRUNC` since, a large file is one held in memory)
    if let Some(of) = j.large.as_ref().filter(|of| of.spooled()) {
        return store_large(&j.obj, of).then_some(()).ok_or(-EIO);
    }
    // Emptied or written by a descriptor while the bytes were on their way to the disk, they are old, and brought back
    // what was gone: stored again
    for _ in 0..TRIES {
        let before = changes_of(&j.obj);
        let bytes = content(&j.obj).ok_or(-EIO)?;
        let news = || (changes_of(&j.obj) != before).then(|| content(&j.obj)).flatten();
        // (the pages of a file from the disk come out of its content, whose lock is held where `news` is asked)
        let of_disk = if j.large.is_some() { news() } else { None };
        j.node.store_mapped(bytes, || if j.large.is_some() { of_disk } else { news() })?;
        if changes_of(&j.obj) == before {
            break;
        }
    }
    Ok(())
}

/// Stores what mappings changed in the file `which` finds, after another processor that is at it. `None`: no such file,
/// or nothing to store.
fn sync(which: impl Fn(&Entry) -> bool) -> Option<Result<(), i64>> {
    loop {
        match turn(&which) {
            Turn::None => return None,
            Turn::Busy => core::hint::spin_loop(),
            Turn::Mine(j) => {
                let r = j.written.then(|| store(&j));
                done(&j.obj);
                return r;
            }
        }
    }
}

/// `fsync` of the file `node`: what its mappings changed is stored, too. `None`: nobody maps it writable.
pub fn sync_node(node: &Arc<Node>) -> Option<Result<(), i64>> {
    sync(|e| e.shared && Arc::ptr_eq(&e.node, node))
}

/// Whether mappings may change the file `node` or its object is not stored yet: then only the object holds all of it.
pub fn changing(node: &Arc<Node>) -> bool {
    of(&mut FILES.lock(), node, true).is_some_and(|e| e.written || e.storing)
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
        whole &= sync(|e| Arc::ptr_eq(&e.obj, &o)).is_none_or(|r| r.is_ok());
    }
    whole
}

/// The object of a file that a removed group mapped first, and others still have (a library), belongs to the parent
/// group from now on (`groups::settle`).
pub fn inherit() {
    for e in FILES.lock().iter() {
        crate::heap::inherit::shared(&e.obj);
        crate::heap::inherit::weak(&e.checked);
        e.obj.inherit();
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

/// The files that the address space `sp` can change through its mappings: its process has ended for its parent when they
/// are stored (`proc::bury`, [`pending`]).
pub fn changed_by(sp: &crate::paging::AddrSpace) -> Vec<Arc<MemObj>> {
    if FILES.lock().is_empty() {
        return Vec::new();
    }
    let file = |o: &Arc<MemObj>| changes_of(o).is_some();
    let of = |b: &Backing| match b {
        Backing::Obj(o, true, _) if file(o) => Some(o.clone()),
        _ => None,
    };
    crate::heap::kernel(|| sp.shared.lock().iter().filter_map(|r| of(&r.2)).collect())
}

/// Whether what mappings changed in `obj` is still to be stored. (Somebody else has it mapped: it is stored when that
/// ends; until then every `read` sees the object.)
pub fn pending(obj: &Arc<MemObj>) -> bool {
    FILES.lock().iter().any(|e| Arc::ptr_eq(&e.obj, obj) && (e.storing || e.written && e.obj.map_count() == 0))
}

/// Whether a file that mappings changed is being stored or still to be stored (before the machine goes).
pub fn unstored() -> bool {
    FILES.lock().iter().any(|e| e.storing || e.written && e.obj.map_count() == 0)
}

/// Stores the written file objects that no mapping holds any more and forgets them. Called by the
/// scheduler without the process lock (`proc::bury`) and before the machine is switched off.
pub fn settle() {
    if !ENDED.swap(false, core::sync::atomic::Ordering::AcqRel) {
        return;
    }
    // (stored first, forgotten after: in between a `read` of the file still sees the object. One that another
    // processor stores is left to that one, [`done`])
    while let Turn::Mine(j) = turn(|e| e.obj.map_count() == 0 && !e.storing) {
        if j.written {
            let _ = store(&j);
        }
        done(&j.obj);
    }
}

/// The file `node` gets other bytes than it had: who has it mapped privately keeps the copy.
fn changes(node: &Arc<Node>) {
    let mut l = FILES.lock();
    if let Some(i) = l.iter().position(|e| !e.shared && Arc::ptr_eq(&e.node, node)) {
        let gone = l.swap_remove(i);
        drop(l);
        drop(gone);
    }
}

/// A descriptor changes the file `node`: `change` does the same to its object. The caller holds the lock of the file's
/// content (`held`) – both change at once, or a store in between took one without the other –, but not for a file from
/// the disk, whose pages come out of that content: it calls again without.
fn follow(node: &Arc<Node>, held: bool, change: impl FnOnce(&MemObj)) {
    changes(node);
    let obj = of(&mut FILES.lock(), node, true).filter(|e| !held || e.large.is_none()).map(|e| e.obj.clone());
    if let Some(o) = obj {
        change(&o);
        if let Some(e) = of(&mut FILES.lock(), node, true) {
            e.changed += 1;
        }
    }
}

/// `write` on a descriptor of a mapped file: the mappings see the bytes too (`held`: [`follow`]).
pub fn wrote(node: &Arc<Node>, held: bool, pos: u64, data: &[u8]) {
    follow(node, held, |o| {
        let _ = o.write(pos, data);
    });
}

/// `ftruncate` on a descriptor of a mapped file, or `O_TRUNC`: the object has the new size at once (`held`: [`follow`]).
pub fn truncated(node: &Arc<Node>, held: bool, len: u64) {
    follow(node, held, |o| {
        let _ = o.resize(len);
    });
}

/// Whether the pages of the mapped file `node` come from the disk ([`follow`]).
pub fn of_disk(node: &Arc<Node>) -> bool {
    of(&mut FILES.lock(), node, true).is_some_and(|e| e.large.is_some())
}
