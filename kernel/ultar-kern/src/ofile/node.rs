//! Which file it is: the one thing every open description and every mapping of a file share.
//!
//! A path says where a file was when it was opened. After a rename it names nothing, or another file: a
//! mapping was stored under the old name again and over the file that had taken its place, a lock was
//! looked up at a name nobody used any more, and `fstatfs` told of the wrong disk (docs/OFFEN-PLAN.md
//! 7.35; before 24.12.2026 `flock.rs`, `filemap.rs` and `statfs` went by the path of the `open`). A
//! [`Node`] follows the file through its renames and stays when its name goes away.
//!
//! What is written is stored under the name the file has at that moment; nobody renames, replaces or
//! removes it meanwhile ([`still`]): otherwise a file came back under the name it had just lost.
//!
//! Order of the locks: [`Node::bytes`], then a content (`ofile.rs`), then [`Node::storing`], then the table [`NODES`],
//! then a node's own fields.

use super::Content;
use crate::perm::Attr;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::{Mutex, MutexGuard};

const EIO: i64 = 5;

/// A file or directory that is open or mapped.
pub struct Node {
    place: Mutex<Place>,
    /// What is open of it; nothing while only a mapping has it.
    content: Mutex<Weak<Mutex<Content>>>,
    /// Held while it is stored under its name, and while that name changes.
    storing: Mutex<()>,
    /// Held while its bytes change in two places ([`Node::hold_bytes`]).
    bytes: Mutex<()>,
    dir: bool,
}

struct Place {
    /// The name it has, or had last.
    path: String,
    /// `false` once it was removed, or replaced by a rename.
    named: bool,
    /// Mode and owner it had when its name went away (gone.rs).
    left: Option<Attr>,
}

/// How many times a mapping was stored ([`Node::store_mapped`]).
static STORED: AtomicU64 = AtomicU64::new(0);

/// The number of stores of mappings so far: what was read from a file system while it moved may be older.
pub fn stored_mappings() -> u64 {
    STORED.load(Ordering::SeqCst)
}

/// The files and directories that are open or mapped, by the name they have now.
static NODES: Mutex<Vec<(String, Weak<Node>)>> = Mutex::new(Vec::new());

impl Node {
    /// The name it has now; `None`: it was removed or replaced.
    pub fn path(&self) -> Option<String> {
        let p = self.place.lock();
        p.named.then(|| p.path.clone())
    }

    /// The name it has, or had last: it lies on that file system, whatever stands at the name now.
    pub fn last(&self) -> String {
        self.place.lock().path.clone()
    }

    /// Mode and owner it had when its name went away.
    pub fn left(&self) -> Option<Attr> {
        self.place.lock().left
    }

    /// The bytes its open descriptions share, while there are any.
    pub(super) fn content(&self) -> Option<Arc<Mutex<Content>>> {
        self.content.lock().upgrade()
    }

    /// `content` is what is open of it from now on.
    pub(super) fn opened(&self, content: &Arc<Mutex<Content>>) {
        *self.content.lock() = Arc::downgrade(content);
    }

    /// Keeps its name as it is while the answer lives.
    pub(super) fn hold_name(&self) -> MutexGuard<'_, ()> {
        self.storing.lock()
    }

    /// One at a time while the answer lives: a descriptor changes the file and then what is mapped of it, or what
    /// mappings changed goes back into a file that is not held in memory. (Until 25.12.2026 both at once: a `write` right
    /// after `munmap` was gone when the older bytes of the mapping went over it, `grossdatei append`.)
    pub fn hold_bytes(&self) -> MutexGuard<'_, ()> {
        self.bytes.lock()
    }

    /// Stores `bytes` as the whole file (a mapping, `filemap.rs`); its open descriptions have them too then (or its
    /// `news`, [`Content::stored`]). Without a name only those: there is nowhere to store it, as on Linux.
    pub fn store_mapped(
        &self,
        bytes: Arc<Vec<u8>>,
        news: impl FnOnce() -> Option<Arc<Vec<u8>>>,
    ) -> Result<(), i64> {
        // A mapping that changed nothing writes nothing: a store gives the file the time of now. After the last close
        // the file itself says what it has. (Until 25.12.2026 that was not asked, and a time given with `futimens`
        // before `munmap` and `close` was lost: the scheduler stores once more when the last mapping has gone, and
        // only when it came before the close it found the bytes unchanged)
        let open = self.content().map(|c| {
            let c = c.lock();
            !c.dirty && c.spool.is_none() && *c.data == *bytes
        });
        let stored = {
            let _name = self.hold_name();
            let path = self.path();
            let same = open.unwrap_or_else(|| {
                path.as_deref()
                    .and_then(crate::fs::read_all)
                    .is_some_and(|had| *had == *bytes)
            });
            match path {
                // (and who has it open keeps what they have: they may have emptied and written it since that look)
                Some(p) if same => return crate::fs::sync_path(&p).then_some(()).ok_or(-EIO),
                Some(p) => crate::fs::store_file_res(&p, bytes.clone()),
                None => Ok(()),
            }
        };
        // Counted first, looked up after: whoever opened the file while it was being stored read the bytes of before from
        // the file system. Either it is found here, or it sees the count (until 25.12.2026 only who had it open before
        // the store got the bytes: a program that read a file right after the one that had mapped it ended read zeros)
        STORED.fetch_add(1, Ordering::SeqCst);
        if let Some(c) = self.content().filter(|_| stored.is_ok()) {
            c.lock().stored(bytes, news);
        }
        stored
    }

    fn nameless(&self) {
        self.place.lock().named = false;
    }

    fn moved_to(&self, path: &str) {
        self.place.lock().path = String::from(path);
    }
}

type Table = Vec<(String, Weak<Node>)>;

fn find(nodes: &Table, path: &str, dir: bool) -> Option<Arc<Node>> {
    nodes
        .iter()
        .filter(|(p, _)| p == path)
        .filter_map(|(_, n)| n.upgrade())
        .find(|n| n.dir == dir)
}

/// The file (`dir`: the directory) at `path`: the node of whoever has it open or mapped, or a new one.
/// `None`: no memory for the table.
pub fn at(path: &str, dir: bool) -> Option<Arc<Node>> {
    at_locked(&mut NODES.lock(), path, dir)
}

fn at_locked(nodes: &mut Table, path: &str, dir: bool) -> Option<Arc<Node>> {
    nodes.retain(|(_, n)| n.strong_count() > 0);
    if let Some(n) = find(nodes, path, dir) {
        return Some(n);
    }
    // the table is shared, and a node outlives the process that opened it first: both belong to the
    // kernel, not to the caller's group (a list grown in a cell stayed charged to the removed cell,
    // GRENZTEST OFFEN-PLAN 3.24)
    crate::heap::kernel(|| {
        if !crate::mem::try_reserve(nodes, 1) {
            return None;
        }
        let node = Arc::new(Node {
            place: Mutex::new(Place {
                path: String::from(path),
                named: true,
                left: None,
            }),
            content: Mutex::new(Weak::new()),
            storing: Mutex::new(()),
            bytes: Mutex::new(()),
            dir,
        });
        nodes.push((String::from(path), Arc::downgrade(&node)));
        Some(node)
    })
}

/// Runs `make` for the file at `path` with its node when nothing is open of it, else gives what is open.
/// `None`: no memory.
pub(super) fn content_at(
    path: &str,
    make: impl FnOnce(Arc<Node>) -> Content,
) -> Option<Arc<Mutex<Content>>> {
    let mut nodes = NODES.lock();
    let node = at_locked(&mut nodes, path, false)?;
    if let Some(c) = node.content() {
        return Some(c);
    }
    let content = crate::heap::kernel(|| Arc::new(Mutex::new(make(node.clone()))));
    node.opened(&content);
    Some(content)
}

/// The file at `path` when somebody has it open or mapped.
pub(super) fn known(path: &str) -> Option<Arc<Node>> {
    find(&NODES.lock(), path, false)
}

/// What is open of the file at `path`, if anything.
pub(super) fn open_at(path: &str) -> Option<Arc<Mutex<Content>>> {
    known(path)?.content()
}

/// Whether somebody has the file at `path` open and its bytes in memory: they may be newer than those on the disk.
pub fn is_open(path: &str) -> bool {
    open_at(path).is_some()
}

/// Whether `path` is `at` or lies below it.
fn within(path: &str, at: &str) -> bool {
    path.strip_prefix(at)
        .is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

/// Runs `change`, which renames, replaces or removes what is at `paths` (a directory with all that is
/// in it), while nothing of it is being stored under its name.
pub fn still<R>(paths: [&str; 2], change: impl FnOnce() -> R) -> R {
    let mut held: Vec<Arc<Node>> = {
        let nodes = NODES.lock();
        nodes
            .iter()
            .filter(|(p, _)| paths.iter().any(|at| within(p, at)))
            .filter_map(|(_, n)| n.upgrade())
            .collect()
    };
    // two renames in opposite directions take them in the same order
    held.sort_by_key(Arc::as_ptr);
    let _names: Vec<MutexGuard<()>> = held.iter().map(|n| n.hold_name()).collect();
    change()
}

/// Before the file at `path` is removed or replaced: its mode and owner are kept for the
/// descriptors that are open on it.
pub fn leaving(path: &str) {
    let node = find(&NODES.lock(), path, false);
    if let Some(node) = node {
        let attr = crate::perm::of(path);
        node.place.lock().left = attr;
    }
}

/// The file at `path` was removed: what open descriptions and mappings write from now on is not stored
/// (it would bring the file back), and a later open of the name is a new file.
pub fn removed(path: &str) {
    NODES.lock().retain(|(p, n)| match n.upgrade() {
        Some(n) if p == path => {
            n.nameless();
            false
        }
        other => other.is_some(),
    });
}

/// The file at `old` was renamed to `new`: open descriptions store at the new name from now on (as
/// on Linux, where they keep writing into the renamed file), and a later open of `new` joins them.
/// What was open at `new` before is no longer that file (it was replaced).
pub fn renamed(old: &str, new: &str) {
    removed(new);
    moved(old, new, false);
}

/// The directory `old` was moved to `new` with its contents: what is open of it and below it is at its
/// new place.
pub fn renamed_tree(old: &str, new: &str) {
    removed(new);
    moved(old, new, true);
}

fn moved(old: &str, new: &str, tree: bool) {
    let mut nodes = NODES.lock();
    for (p, n) in nodes.iter_mut() {
        if !within(p, old) || !tree && p != old {
            continue;
        }
        crate::heap::kernel(|| {
            let now = alloc::format!("{new}{}", &p[old.len()..]);
            if let Some(n) = n.upgrade() {
                n.moved_to(&now);
            }
            *p = now;
        });
    }
}

/// Whether a file below the directory `at` is open or mapped.
pub fn open_below(at: &str) -> bool {
    let below = alloc::format!("{at}/");
    NODES
        .lock()
        .iter()
        .any(|(p, n)| p.starts_with(&below) && n.upgrade().is_some_and(|n| !n.dir))
}
