//! The session: which documents the tabs of a window show, where the person is in each, and
//! which copy holds a tab's unsaved text ([`crate::recover`]). The next start brings them back.
//!
//! Every running window has a session of its own and holds its place ([`Slot`]). A start
//! takes every session no window holds: after a crash, a power cut or the end of the person's
//! session those are all the windows that were open. A window closed in order leaves its
//! session only when it was the last one – as a browser brings back the last window, not every
//! one ever closed. Only names, places and positions are kept here, never text.

use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_office::slots::Slot;

/// Sessions beside each other (windows at the same time).
const SLOTS: u32 = 64;
/// First line of the file: what it is, and its form.
const HEAD: &str = "ultar-editor session 1";
/// Shortest time between two writes (the caret moves with every key).
pub const INTERVAL: Duration = Duration::from_secs(5);

/// A tab as the session keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// The file (`None`: a document that has no place here).
    pub path: Option<PathBuf>,
    /// The name it is shown under, when it has no place.
    pub name: Option<String>,
    /// Where the caret stands (byte in the text).
    pub caret: usize,
    /// The first line shown.
    pub first: usize,
    /// The copy that holds its unsaved text.
    pub copy: Option<String>,
}

/// The tabs of a window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    /// In their order.
    pub tabs: Vec<Entry>,
    /// The one that is shown.
    pub shown: usize,
}

/// A value that stays one line of the file.
fn line(value: &str) -> Option<&str> {
    (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
}

impl Session {
    /// The file's text.
    fn write(&self) -> String {
        let mut out = format!("{HEAD}\nshown {}\n", self.shown);
        for tab in &self.tabs {
            out.push_str(&format!("tab {} {}\n", tab.caret, tab.first));
            let path = tab.path.as_deref().and_then(Path::to_str);
            let values = [
                ("path", path),
                ("name", tab.name.as_deref()),
                ("copy", tab.copy.as_deref()),
            ];
            for (key, value) in values {
                if let Some(value) = value.and_then(line) {
                    out.push_str(&format!("{key} {value}\n"));
                }
            }
        }
        out
    }

    /// Reads the file's text; `None` when it is none of ours. What is not understood in it is
    /// left out: a damaged line costs its tab's place, never the others.
    fn read(text: &str) -> Option<Session> {
        let mut lines = text.lines();
        lines.next().filter(|head| *head == HEAD)?;
        let mut session = Session::default();
        for text in lines {
            let (key, value) = text.split_once(' ').unwrap_or((text, ""));
            match (key, session.tabs.last_mut()) {
                ("shown", _) => session.shown = value.parse().unwrap_or(0),
                ("tab", _) => {
                    let (caret, first) = value.split_once(' ').unwrap_or((value, ""));
                    session.tabs.push(Entry {
                        caret: caret.parse().unwrap_or(0),
                        first: first.parse().unwrap_or(0),
                        ..Entry::default()
                    });
                }
                ("path", Some(tab)) => tab.path = Some(PathBuf::from(value)),
                ("name", Some(tab)) => tab.name = Some(value.to_owned()),
                ("copy", Some(tab)) => tab.copy = Some(value.to_owned()),
                _ => {}
            }
        }
        Some(session)
    }

    /// What a window closed in order leaves: the files. A document without a file, and unsaved
    /// text, were saved or given up.
    pub fn only_files(&mut self) {
        let before = self.tabs.iter().take(self.shown);
        self.shown = before.filter(|t| t.path.is_some()).count();
        self.tabs.retain(|t| t.path.is_some());
        self.shown = self.shown.min(self.tabs.len().saturating_sub(1));
        for tab in &mut self.tabs {
            tab.copy = None;
        }
    }

    /// The tabs of `other` behind these; a file or a copy both have is there once.
    fn join(&mut self, other: Session) {
        for tab in other.tabs {
            let same = |t: &Entry| {
                let path = tab.path.is_some() && t.path == tab.path;
                path || (tab.copy.is_some() && t.copy == tab.copy)
            };
            if !self.tabs.iter().any(same) {
                self.tabs.push(tab);
            }
        }
    }
}

/// The session of this window on the disk.
#[derive(Default)]
pub struct Store {
    dir: PathBuf,
    own: Option<Slot>,
    /// Sessions taken over at the start: they go once this window's own holds their tabs.
    taken: Vec<Slot>,
    /// What the file holds.
    written: String,
    last: Option<Duration>,
}

impl Store {
    /// Sessions live in `dir` (made when the first one is written).
    pub fn new(dir: PathBuf) -> Store {
        Store {
            dir,
            ..Store::default()
        }
    }

    fn places(&self) -> impl Iterator<Item = PathBuf> + '_ {
        (0..SLOTS).map(|n| self.dir.join(n.to_string()))
    }

    /// The tabs of every session no running window holds, the latest first; this window holds
    /// those sessions until its own has the tabs.
    pub fn take(&mut self) -> Session {
        let there = |base: &PathBuf| base.with_extension("tabs").is_file();
        let slots: Vec<Slot> = self
            .places()
            .filter(there)
            .filter_map(Slot::take_alone)
            .collect();
        let mut found: Vec<_> = slots
            .iter()
            .filter_map(|slot| {
                let file = slot.file("tabs");
                let time = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
                Some((time, Session::read(&std::fs::read_to_string(file).ok()?)?))
            })
            .collect();
        found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        self.taken = slots;
        let mut found = found.into_iter().map(|(_, session)| session);
        let mut session = found.next().unwrap_or_default();
        found.for_each(|other| session.join(other));
        session
    }

    /// Whether it is time to look at the tabs again (at most every [`INTERVAL`]).
    pub fn due(&self, now: Duration) -> bool {
        self.last.is_none_or(|t| now.saturating_sub(t) >= INTERVAL)
    }

    /// Time passes (`now` from any steady clock): writes `session` when it is another one than
    /// before, at most every [`INTERVAL`].
    pub fn tick(&mut self, session: &Session, now: Duration) {
        if !self.due(now) {
            return;
        }
        let text = session.write();
        if text != self.written && self.save(text).is_some() {
            self.last = Some(now);
        }
    }

    fn save(&mut self, text: String) -> Option<()> {
        if self.own.is_none() {
            std::fs::create_dir_all(&self.dir).ok()?;
            let free = |base: &PathBuf| !base.with_extension("tabs").exists();
            let own = self.places().filter(free).find_map(Slot::take);
            self.own = own;
        }
        let file = self.own.as_ref()?.file("tabs");
        ultar_office::replace::replace(&file, text.as_bytes()).ok()?;
        self.written = text;
        for old in self.taken.drain(..) {
            old.remove(&["tabs"]);
        }
        Some(())
    }

    /// Whether another window runs.
    fn others(&self) -> bool {
        let mine: Vec<_> = self.own.iter().chain(&self.taken).map(Slot::name).collect();
        let of = |base: &PathBuf| base.file_name().map(|n| n.to_string_lossy().into_owned());
        self.places()
            .filter(|base| base.with_extension("lock").exists())
            .filter(|base| !mine.contains(&of(base)))
            .any(|base| Slot::take(base).is_none())
    }

    /// The window closes in order: `session` stays for the next start when it was the last
    /// window, otherwise it goes with the window.
    pub fn close(&mut self, session: &Session) {
        let text = session.write();
        if self.others() || session.tabs.is_empty() {
            for slot in self.taken.drain(..).chain(self.own.take()) {
                slot.remove(&["tabs"]);
            }
        } else if text != self.written || !self.taken.is_empty() {
            self.save(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn at(path: &str) -> Entry {
        Entry {
            path: Some(PathBuf::from(path)),
            caret: 7,
            first: 3,
            ..Entry::default()
        }
    }

    fn of(tabs: Vec<Entry>) -> Session {
        Session { tabs, shown: 0 }
    }

    #[test]
    fn a_session_is_read_as_it_was_written_and_damage_costs_only_its_line() {
        let copy = Entry {
            name: Some("Notiz ä".into()),
            copy: Some("untitled-0".into()),
            ..Entry::default()
        };
        let session = Session {
            tabs: vec![at("/areas/documents/a b.txt"), copy, at("/areas/home/c")],
            shown: 2,
        };
        assert_eq!(Session::read(&session.write()), Some(session.clone()));
        assert_eq!(Session::read(""), None);
        assert_eq!(Session::read("something else\ntab 1 1"), None);
        let damaged = session.write().replace("tab 7 3", "tab x");
        let read = Session::read(&damaged).unwrap();
        assert_eq!(read.tabs.len(), 3);
        assert_eq!((read.tabs[0].caret, read.tabs[0].first), (0, 0));
        assert_eq!(read.tabs[0].path, session.tabs[0].path);
        // a name that would break the lines is not written
        let mut odd = session;
        odd.tabs[1].name = Some("a\npath /etc/passwd".into());
        let read = Session::read(&odd.write()).unwrap();
        assert_eq!((read.tabs[1].name.clone(), read.tabs.len()), (None, 3));
    }

    #[test]
    fn the_next_start_takes_the_sessions_nobody_holds() {
        let d = dir("take");
        let (mut one, mut two) = (Store::new(d.clone()), Store::new(d.clone()));
        assert_eq!(one.take(), Session::default());
        one.tick(&of(vec![at("/a"), at("/b")]), Duration::ZERO);
        two.tick(&of(vec![at("/b"), at("/c")]), Duration::ZERO);
        // both windows run: a third one finds nothing
        assert_eq!(Store::new(d.clone()).take(), Session::default());
        // both end without closing: all their files come back, each once
        drop((one, two));
        let mut next = Store::new(d.clone());
        let mut paths: Vec<_> = next.take().tabs.into_iter().map(|t| t.path).collect();
        paths.sort();
        let all = ["/a", "/b", "/c"].map(|p| Some(PathBuf::from(p)));
        assert_eq!(paths, all);
        // ends again before it wrote its own: nothing is lost
        drop(next);
        let mut next = Store::new(d.clone());
        let session = next.take();
        assert_eq!(session.tabs.len(), 3);
        next.tick(&session, Duration::ZERO);
        drop(next);
        let files = std::fs::read_dir(&d).unwrap().flatten();
        let tabs = files.filter(|f| f.path().extension().is_some_and(|x| x == "tabs"));
        assert_eq!(tabs.count(), 1, "one session holds them now");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_window_closed_in_order_leaves_its_session_only_as_the_last_one() {
        let d = dir("close");
        let (mut one, mut two) = (Store::new(d.clone()), Store::new(d.clone()));
        let (first, second) = (of(vec![at("/a")]), of(vec![at("/b")]));
        one.tick(&first, Duration::ZERO);
        two.tick(&second, Duration::ZERO);
        one.close(&first);
        drop(one);
        two.close(&second);
        drop(two);
        let mut next = Store::new(d.clone());
        assert_eq!(next.take(), second);
        // closed before it wrote a session of its own: what it took over is no other window
        next.close(&second);
        drop(next);
        let mut next = Store::new(d.clone());
        assert_eq!(next.take(), second);
        // only files come back; a new document and unsaved text were saved or given up
        let new = Entry {
            name: Some("Notiz".into()),
            copy: Some("untitled-0".into()),
            ..Entry::default()
        };
        let mut mixed = of(vec![new.clone(), at("/a"), new, at("/b")]);
        mixed.shown = 3;
        mixed.tabs[1].copy = Some("x-0".into());
        mixed.only_files();
        assert_eq!((mixed.tabs, mixed.shown), (vec![at("/a"), at("/b")], 1));
        // no document is left open: nothing comes back
        next.close(&Session::default());
        drop(next);
        assert_eq!(Store::new(d.clone()).take(), Session::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_file_is_written_when_something_changed_and_not_with_every_key() {
        let d = dir("rate");
        let mut store = Store::new(d.clone());
        let mut session = of(vec![at("/a")]);
        store.tick(&session, Duration::ZERO);
        let read = || std::fs::read_to_string(d.join("0.tabs")).unwrap();
        assert!(read().contains("tab 7 3"));
        session.tabs[0].caret = 8;
        store.tick(&session, Duration::from_secs(1));
        assert!(read().contains("tab 7 3"), "too soon");
        store.tick(&session, INTERVAL);
        assert!(read().contains("tab 8 3"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
