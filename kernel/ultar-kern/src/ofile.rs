//! Open files (POSIX open file descriptions). Every `open` of a path shares the file's content with
//! every other open of the same path while one is open: a write through one descriptor is read
//! through another at once, `O_APPEND` writers of two processes add up instead of overwriting each
//! other, and no descriptor puts back an older copy when it closes. `dup` and `fork` share the whole
//! description (content and position), as on Linux.
//!
//! The file systems store whole files (`fs::store_file`): a written content is stored when a
//! writing descriptor closes, with `fsync`, and when the last description of the path goes away.
//! Before, each descriptor held its own copy and the last close won (`ps > file` over an existing
//! file came out empty: the shell's empty copy replaced what its child had written).

use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// The bytes of an open file, shared by all its descriptions.
pub struct Content {
    /// The file's bytes as the descriptors see them.
    pub data: Arc<Vec<u8>>,
    /// Written since the last store.
    pub dirty: bool,
    /// Where the content is stored: the path it was opened at, the new one after a rename, `None`
    /// after the file was removed (what is written then is not stored, as on Linux).
    pub path: Option<String>,
}

/// One open file description: the shared content and this description's position.
pub struct OpenFile {
    content: Arc<Mutex<Content>>,
    pos: AtomicU64,
}

/// The contents of the paths that are open now (weak: a content goes with its last description).
static OPEN: Mutex<Vec<(String, Weak<Mutex<Content>>)>> = Mutex::new(Vec::new());

impl OpenFile {
    /// A description of `path` at position 0: the content of an open of the same path if there is
    /// one, else `stored` (the bytes on the file system). `None`: no memory for the table.
    pub fn open(path: &str, stored: Arc<Vec<u8>>) -> Option<Arc<OpenFile>> {
        let content = shared(path, stored)?;
        Some(Arc::new(OpenFile {
            content,
            pos: AtomicU64::new(0),
        }))
    }

    /// A description of `path` that empties the file (`O_TRUNC`, `O_CREAT` of a new file): the
    /// shared content becomes empty for every description of the path.
    pub fn open_empty(path: &str) -> Option<Arc<OpenFile>> {
        let f = OpenFile::open(path, Arc::new(Vec::new()))?;
        {
            let mut c = f.content.lock();
            c.data = Arc::new(Vec::new());
            c.dirty = false;
        }
        Some(f)
    }

    /// The bytes now (a cheap handle; a later write makes its own copy).
    pub fn data(&self) -> Arc<Vec<u8>> {
        self.content.lock().data.clone()
    }

    /// The size now.
    pub fn len(&self) -> u64 {
        self.content.lock().data.len() as u64
    }

    /// The position of this description.
    pub fn pos(&self) -> u64 {
        self.pos.load(Ordering::SeqCst)
    }

    /// Sets the position of this description.
    pub fn set_pos(&self, pos: u64) {
        self.pos.store(pos, Ordering::SeqCst);
    }

    /// Changes the bytes under the content's lock; a successful change marks them written.
    pub fn change<R, E>(&self, f: impl FnOnce(&mut Arc<Vec<u8>>) -> Result<R, E>) -> Result<R, E> {
        let mut c = self.content.lock();
        let r = f(&mut c.data)?;
        c.dirty = true;
        Ok(r)
    }

    /// Where to store and the bytes, when they were written since the last store (they count as
    /// stored now). Nothing for a removed file.
    pub fn take_written(&self) -> Option<(String, Arc<Vec<u8>>)> {
        let mut c = self.content.lock();
        if !c.dirty {
            return None;
        }
        c.dirty = false;
        Some((c.path.clone()?, c.data.clone()))
    }

    /// Storing what [`OpenFile::take_written`] gave failed: it counts as written again.
    pub fn unstored(&self) {
        self.content.lock().dirty = true;
    }

    /// The file was stored with `bytes` from elsewhere (a shared mapping): every description sees
    /// them, nothing is left to store.
    pub fn stored(&self, bytes: Arc<Vec<u8>>) {
        let mut c = self.content.lock();
        c.data = bytes;
        c.dirty = false;
    }

    /// Whether this description is the last one holding the content.
    pub fn last(self: &Arc<Self>) -> bool {
        Arc::strong_count(self) == 1 && Arc::strong_count(&self.content) == 1
    }
}

/// The content of `path` shared with its open descriptions, or a new one with `stored`.
fn shared(path: &str, stored: Arc<Vec<u8>>) -> Option<Arc<Mutex<Content>>> {
    let mut open = OPEN.lock();
    open.retain(|(_, w)| w.strong_count() > 0);
    if let Some(c) = open
        .iter()
        .find(|(p, _)| p == path)
        .and_then(|(_, w)| w.upgrade())
    {
        return Some(c);
    }
    let content = crate::heap::kernel(|| {
        Arc::new(Mutex::new(Content {
            data: stored,
            dirty: false,
            path: Some(String::from(path)),
        }))
    });
    if !crate::mem::try_reserve(&mut open, 1) {
        return None;
    }
    crate::heap::kernel(|| open.push((String::from(path), Arc::downgrade(&content))));
    Some(content)
}

/// The file at `old` was renamed to `new`: open descriptions store at the new name from now on (as
/// on Linux, where they keep writing into the renamed file), and a later open of `new` joins them.
/// What was open at `new` before is no longer that file (it was replaced).
pub fn renamed(old: &str, new: &str) {
    let mut open = OPEN.lock();
    // the file that was at `new` is gone: its descriptions store nothing over the renamed one
    for (p, w) in open.iter() {
        if p == new {
            if let Some(c) = w.upgrade() {
                c.lock().path = None;
            }
        }
    }
    open.retain(|(p, w)| p != new && w.strong_count() > 0);
    for (p, w) in open.iter_mut() {
        if p == old {
            crate::heap::kernel(|| {
                if let Some(c) = w.upgrade() {
                    c.lock().path = Some(String::from(new));
                }
                *p = String::from(new);
            });
        }
    }
}

/// The directory `old` was moved to `new` with its contents: open files below it store at their
/// new place.
pub fn renamed_tree(old: &str, new: &str) {
    let below = alloc::format!("{old}/");
    let mut open = OPEN.lock();
    for (p, w) in open.iter_mut() {
        if let Some(rest) = p.strip_prefix(&below) {
            let moved = crate::heap::kernel(|| alloc::format!("{new}/{rest}"));
            crate::heap::kernel(|| {
                if let Some(c) = w.upgrade() {
                    c.lock().path = Some(moved.clone());
                }
            });
            *p = moved;
        }
    }
}

/// The file at `path` was removed: what open descriptions write from now on is not stored (it
/// would bring the file back), and a later open of the name is a new file.
pub fn removed(path: &str) {
    let mut open = OPEN.lock();
    for (p, w) in open.iter() {
        if p == path {
            if let Some(c) = w.upgrade() {
                c.lock().path = None;
            }
        }
    }
    open.retain(|(p, w)| p != path && w.strong_count() > 0);
}
