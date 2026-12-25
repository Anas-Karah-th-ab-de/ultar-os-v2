//! The work of the outer places with the services (part of [`crate::app::App`];
//! `crate::outer`): listing a separated area or a paired device, copying out of a separated
//! area, fetching, sharing.
//!
//! Copying out: the files are opened through the broker (one descriptor each, read-only) and
//! the folders made here first; the bytes are then copied on a thread of their own, so the
//! window stays usable while a large file comes across. A copy never runs: it is made `0644`
//! (folders `0755`) in the person's folder, whatever the file was there.

use crate::app::App;
use crate::fs::{free_name, AreaId, Entry, Fs, FsError, Kind, Loc};
use crate::outer::{Want, MAX_IMPORT};
use crate::service::{ItemKind, Listed};
use crate::update;
use std::fs::File;
use std::sync::mpsc::{channel, Receiver};

/// What a copy out of a separated area gives back when its bytes are across: how many files,
/// and the one to open afterwards.
pub(crate) type Imported = (usize, Option<Loc>);

/// One file to copy: the open source and the new file.
type Pair = (File, File);

/// A copy out of one separated area being prepared.
struct Taking {
    app: String,
    all: bool,
    pairs: Vec<Pair>,
}

fn entry_of(l: Listed) -> Entry {
    Entry {
        name: l.name,
        kind: match l.kind {
            ItemKind::Folder => Kind::Folder,
            ItemKind::File => Kind::File,
            ItemKind::Link => Kind::Link,
            ItemKind::Other => Kind::Other,
        },
        size: l.size,
        modified: l.modified,
        mode: 0,
    }
}

/// Makes the folder `name` in `target` and opens it (never through a link).
fn make_folder(target: &std::os::fd::OwnedFd, name: &str) -> Result<std::os::fd::OwnedFd, FsError> {
    use rustix::fs::{mkdirat, openat, Mode, OFlags};
    crate::fs::check_name(name)?;
    mkdirat(target, name, Mode::from_raw_mode(0o775)).map_err(|_| FsError::Exists)?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    openat(target, name, flags, Mode::empty()).map_err(|_| FsError::Io)
}

fn copy_pairs(pairs: Vec<Pair>) -> usize {
    let mut done = 0;
    for (mut from, mut to) in pairs {
        if std::io::copy(&mut from, &mut to).is_ok() {
            done += 1;
        }
    }
    done
}

impl App {
    /// The items of the outer place shown (a separated area or a paired device).
    pub(crate) fn list_outer(&mut self) -> Result<Vec<Entry>, FsError> {
        let folder = self.state.folder.clone();
        let all = self.state.outside.outer.all;
        let listed = match &folder.area {
            AreaId::Separate(app) => self.ports.places.list(app, &folder.parts, all),
            AreaId::Peer(device) => self.ports.places.peer_list(device, &folder.parts),
            _ => return Err(FsError::NotFound),
        };
        let listed = listed.map_err(|e| match e {
            crate::service::PortError::Refused => FsError::Permission,
            _ => FsError::Io,
        })?;
        Ok(listed.into_iter().map(entry_of).collect())
    }

    /// Does what [`crate::outer`] asked for.
    pub(crate) fn outer(&mut self, want: Want) {
        match want {
            Want::Areas => self.state.outside.outer.areas = self.ports.places.areas(),
            Want::Unlock => self.ports.places.unlock(),
            Want::Lock => self.ports.places.lock(),
            Want::Import(items, to) => self.import(&items, &to, None),
            Want::Open(loc) => {
                let to = Loc::root(AreaId::Downloads);
                self.import(
                    std::slice::from_ref(&loc),
                    &to,
                    loc.name().map(str::to_owned),
                );
            }
            Want::Fetch(loc) => {
                let AreaId::Peer(device) = &loc.area else {
                    return;
                };
                if !self.ports.places.peer_fetch(device, &loc.parts) {
                    let name = loc.name().unwrap_or_default();
                    self.state.notice = Some(update::notice_of("files.notice.fetch_failed", name));
                }
            }
            Want::Share(loc, target) => {
                let place = crate::uri::of_loc(&loc);
                self.ports.places.share(&place, &target);
            }
            Want::Shares => self.read_shares(),
            Want::Unshare(id) => {
                let key = if self.ports.places.unshare(&id) {
                    "files.notice.unshared"
                } else {
                    "files.notice.unshare_failed"
                };
                self.state.notice = Some(update::notice_of(key, ""));
                self.read_shares();
            }
        }
    }

    /// Reads the person's shares, and whether the item of each is still there.
    pub(crate) fn read_shares(&mut self) {
        let shares = self.ports.places.shares();
        let there = |s: &crate::service::Share| {
            crate::outer::share_loc(s).is_some_and(|l| self.fs.stat(&l).is_ok())
        };
        let gone = shares.iter().filter(|s| !there(s)).map(|s| s.id.clone());
        let gone = gone.collect();
        let outer = &mut self.state.outside.outer;
        (outer.shares, outer.gone) = (shares, gone);
    }

    /// Copies `items` of a separated area into the folder `to` of the person; `open`: the
    /// name of the one file to open when it is across.
    fn import(&mut self, items: &[Loc], to: &Loc, open: Option<String>) {
        let all = self.state.outside.outer.all;
        let mut pairs = Vec::new();
        let mut first = None;
        for item in items {
            if pairs.len() >= MAX_IMPORT {
                break;
            }
            match self.import_one(item, to, all, &mut pairs) {
                Ok(made) => first = first.or(Some(made)),
                Err(e) => {
                    self.state.dialog = Some(crate::model::Dialog::Failed(e, items.len()));
                    break;
                }
            }
        }
        let opened = open.and(first);
        if self.inline_work {
            let done = copy_pairs(pairs);
            self.imported((done, opened));
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send((copy_pairs(pairs), opened));
        });
        self.between.imports = Some(rx);
    }

    /// Opens (or makes) what `item` needs in `to` and adds its files to `pairs`; the new
    /// item's place.
    fn import_one(
        &mut self,
        item: &Loc,
        to: &Loc,
        all: bool,
        pairs: &mut Vec<Pair>,
    ) -> Result<Loc, FsError> {
        let AreaId::Separate(app) = &item.area else {
            return Err(FsError::NotFound);
        };
        let app = app.clone();
        let (folders, name) = match item.parts.split_last() {
            Some((name, folders)) => (folders.to_vec(), name.clone()),
            None => return Err(FsError::NotFound),
        };
        let listed = self
            .ports
            .places
            .list(&app, &folders, all)
            .map_err(|_| FsError::Permission)?;
        let kind = listed
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.kind)
            .ok_or(FsError::NotFound)?;
        let fs = self.fs.clone();
        let target = fs.dir(to)?;
        let free = free_name(&name, |n| {
            fs.exists(&to.child(n).unwrap_or_else(|_| to.clone()))
        })
        .ok_or(FsError::Exists)?;
        let made = to.child(&free)?;
        let mut path = folders;
        path.push(name);
        let mut taking = Taking {
            app,
            all,
            pairs: std::mem::take(pairs),
        };
        let copied = self.copy_in(&mut taking, &path, kind, &target, &free, 0);
        *pairs = taking.pairs;
        copied.map(|()| made)
    }

    /// One item of the area at `path` (a file or a folder) into `target` as `as_name`.
    fn copy_in(
        &mut self,
        t: &mut Taking,
        path: &[String],
        kind: ItemKind,
        target: &std::os::fd::OwnedFd,
        as_name: &str,
        depth: usize,
    ) -> Result<(), FsError> {
        let (folders, name) = path
            .split_last()
            .map(|(n, f)| (f, n))
            .ok_or(FsError::NotFound)?;
        match kind {
            ItemKind::File if t.pairs.len() < MAX_IMPORT => {
                let from = self
                    .ports
                    .places
                    .open(&t.app, folders, name, t.all)
                    .map_err(|_| FsError::Permission)?;
                let into = Fs::create_in(target, as_name, 0o664)?;
                t.pairs.push((from, into));
                Ok(())
            }
            ItemKind::Folder if depth < crate::fs::MAX_DEPTH => {
                let sub = make_folder(target, as_name)?;
                let items = self
                    .ports
                    .places
                    .list(&t.app, path, t.all)
                    .map_err(|_| FsError::Permission)?;
                for child in items {
                    let mut deeper = path.to_vec();
                    deeper.push(child.name.clone());
                    self.copy_in(t, &deeper, child.kind, &sub, &child.name, depth + 1)?;
                }
                Ok(())
            }
            // links and anything else are left out; what is beyond the bound too
            _ => Ok(()),
        }
    }

    /// The bytes of a copy out of a separated area are across.
    pub(crate) fn imported(&mut self, (count, open): Imported) {
        self.state.notice = Some(crate::update_jobs::notice(
            "files.notice.imported",
            count,
            "",
            false,
        ));
        self.reload();
        if let Some(loc) = open {
            let name = loc.name().unwrap_or_default().to_owned();
            let uri = crate::uri::of_loc(&loc);
            self.apply(vec![crate::action::Effect::Open { uri, name }]);
        }
    }

    /// Follows the copies out and the answers of the broker; `true` when the window changes.
    pub(crate) fn poll_outer(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = self.between.imports.take() {
            match rx.try_recv() {
                Ok(done) => {
                    self.imported(done);
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.between.imports = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        for event in self.ports.places.poll() {
            let more = crate::outer::event(&mut self.state, event);
            self.apply(more);
            changed = true;
        }
        changed
    }
}

/// The receiver of a copy under way.
pub(crate) type Imports = Option<Receiver<Imported>>;
