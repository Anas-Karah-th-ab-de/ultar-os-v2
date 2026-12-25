//! The start page, "This device" and the search everywhere of the window (boards
//! ExplorerStart, ExplorerDevice; `crate::overview`): what they read from the file system.

use super::{item, App};
use crate::fs::{Entry, Kind, Loc};
use crate::model::Item;
use crate::overview::{self, Page};

/// The items of a listing that are shown; names that begin with a dot only when they are wanted
/// (`hidden`), else they go to `unseen`.
pub(super) fn shown_items(all: Vec<Entry>, hidden: bool, unseen: &mut Vec<String>) -> Vec<Item> {
    let mut shown = Vec::with_capacity(all.len());
    for e in all {
        match !hidden && e.name.starts_with('.') {
            true => unseen.push(e.name),
            false => shown.push(item(e)),
        }
    }
    shown
}

impl App {
    /// Whether `loc` is there and no folder.
    pub(super) fn is_file(&self, loc: &Loc) -> bool {
        self.fs.stat(loc).is_ok_and(|e| e.kind != Kind::Folder)
    }

    /// A choice that was given a file to start with begins in its folder, with the file selected.
    pub(super) fn start_beside_a_file(&mut self) {
        let start = self.state.folder.clone();
        if let (Some(folder), true) = (start.parent(), self.is_file(&start)) {
            self.state.folder = folder;
            self.state.selected = start.name().map(str::to_owned).into_iter().collect();
        }
    }

    /// Reads what the page shown needs: the storages and how full they are, or the hits of
    /// the search everywhere.
    pub(crate) fn reload_pages(&mut self) {
        let s = &mut self.state;
        match s.sides.over.page {
            Page::Device | Page::Start => {
                s.sides.over.storages = overview::storages(&self.fs, s);
                // the separated areas of "This device" may have changed (an app installed)
                if s.sides.over.page == Page::Device {
                    s.outside.outer.areas = self.ports.places.areas();
                }
            }
            Page::Shared => s.outside.outer.shares = self.ports.places.shares(),
            Page::Found => {
                let roots = overview::roots(s);
                s.sides.over.found = overview::everywhere(&self.fs, &roots, &s.search.query);
            }
            Page::Folder => {}
        }
    }

    /// A file was opened with its app: it heads "recently used" on the start page.
    pub(crate) fn remember_open(&mut self, uri: &str) {
        let Some(loc) = crate::uri::parse(uri, &self.state.drives) else {
            return;
        };
        let now = (self.clock)();
        self.state.sides.over.start.opened(loc, now);
        let _ = self.state.sides.over.start.save(&self.fs);
    }

    /// Pins the selected folder to the start page or unpins it ("Pin to Start").
    pub(crate) fn toggle_pin(&mut self) {
        let s = &mut self.state;
        let one = match s.selected.as_slice() {
            [n] if s
                .item(n)
                .is_some_and(|i| i.entry.kind == crate::fs::Kind::Folder) =>
            {
                s.folder.child(n).ok()
            }
            [] => Some(s.folder.clone()),
            _ => None,
        };
        let Some(folder) = one else {
            return;
        };
        let pinned = s.sides.over.start.toggle_pin(&folder);
        let _ = s.sides.over.start.save(&self.fs);
        let key = if pinned {
            "files.notice.pinned"
        } else {
            "files.notice.unpinned"
        };
        let name = folder
            .name()
            .map_or_else(|| folder.area.name(), str::to_owned);
        self.state.notice = Some(crate::update::notice_of(key, &name));
    }
}
