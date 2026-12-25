//! Dragging items (OFFEN-PLAN 9.4): where a drop goes and what it does there – in this window,
//! and from one window of Files to another.
//!
//! On one drive a drop moves, to another one it copies (as elsewhere; what only can be read stays
//! where it is that way). Between two windows only the places of the items travel, one on a line,
//! as a type of Files' own. Any app may offer a type of that name, so it is believed only when the
//! compositor says that the drag comes from this app itself; the window it is let go over does the
//! work with its own rights.

use crate::action::{Effect, Target};
use crate::fs::copy::Policy;
use crate::fs::{AreaId, Kind, Loc};
use crate::model::{JobKind, State};

/// The type of the items one window of Files hands to another.
pub const ITEMS: &str = "application/x-ultar-files-items";
/// Most items in one drag between windows.
pub const MAX_ITEMS: usize = 10_000;

/// The items as another window reads them ([`read`]).
pub fn write(items: &[Loc]) -> Vec<u8> {
    // (no name holds a line break: `fs::check_name`)
    let lines: Vec<String> = items.iter().map(Loc::encode).collect();
    lines.join("\n").into_bytes()
}

/// The items of [`write`]; `None`: not such a list. Every name is checked like a typed one.
pub fn read(data: &[u8]) -> Option<Vec<Loc>> {
    let lines = std::str::from_utf8(data).ok()?.split('\n');
    let items: Option<Vec<Loc>> = lines.map(|line| Loc::decode(line).ok()).collect();
    items.filter(|items| items.len() <= MAX_ITEMS && items.iter().all(carried))
}

/// Whether `item` can be dragged to another place: a file of the person's own places or drives,
/// not one of the trash, a separated area or another device, and never a whole place.
fn carried(item: &Loc) -> bool {
    !item.parts.is_empty() && !item.area.is_outer() && item.area != AreaId::Trash
}

/// The selected items as a drag takes them along (none: nothing of this folder is dragged).
pub fn items(s: &State) -> Vec<Loc> {
    let mut items = s.selection();
    items.retain(carried);
    items
}

/// The folder a drop on `target` goes into; the trash is one of its own ([`AreaId::Trash`]).
fn folder(s: &State, target: &Target) -> Option<Loc> {
    let below = |folder: &Loc, items: &[crate::model::Item], name: &str| {
        let item = items.iter().find(|i| i.entry.name == name)?;
        let into = item.entry.kind == Kind::Folder;
        into.then(|| folder.child(name).ok()).flatten()
    };
    let other = s.sides.other.as_ref().map(|d| &d.pane);
    match target {
        Target::Item(name) => below(&s.folder, &s.items, name),
        Target::OtherItem(name) => other.and_then(|p| below(&p.folder, &p.items, name)),
        Target::Side(false) => Some(s.folder.clone()),
        Target::Side(true) => other.map(|p| p.folder.clone()),
        Target::Place(i) => s.places.get(*i).cloned().map(Loc::root),
        Target::Drive(i) => s.drives.get(*i).map(|d| Loc::root(d.area.clone())),
        Target::TrashPlace => s.places.trash.then(|| Loc::root(AreaId::Trash)),
        _ => None,
    }
}

/// Whether something let go at `target` would go anywhere now.
pub fn takes(s: &State, target: &Target) -> bool {
    let read_only = |area: &AreaId| s.drives.iter().any(|d| d.area == *area && d.read_only);
    let free = s.job.is_none() && s.dialog.is_none() && s.outside.pick.is_none();
    let folder = folder(s, target);
    free && folder.is_some_and(|to| !to.area.is_outer() && !read_only(&to.area))
}

/// The storage a place lies on: a drive, or the device itself.
fn storage(area: &AreaId) -> Option<&str> {
    match area {
        AreaId::Drive(name) => Some(name),
        _ => None,
    }
}

/// `items` are let go at `target`: moved into the folder there, copied from another drive, or put
/// into the trash. What is in that folder already stays, and no folder goes into itself.
pub fn dropped(s: &State, mut items: Vec<Loc>, target: &Target) -> Vec<Effect> {
    let Some(to) = folder(s, target).filter(|_| takes(s, target)) else {
        return Vec::new();
    };
    let into_itself = |item: &Loc| *item == to || item.contains(&to);
    items.retain(|i| carried(i) && i.parent().as_ref() != Some(&to) && !into_itself(i));
    let Some(first) = items.first() else {
        return Vec::new();
    };
    let job = if to.area == AreaId::Trash {
        JobKind::Trash(items)
    } else if storage(&first.area) == storage(&to.area) {
        JobKind::Move(items, to, Policy::Ask)
    } else {
        JobKind::Copy(items, to, Policy::Ask)
    };
    vec![Effect::Job(job)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::Entry;
    use crate::model::{Drive, Item};
    use std::slice::from_ref;

    fn at(area: AreaId, parts: &[&str]) -> Loc {
        let root = Loc::root(area);
        parts.iter().fold(root, |l, p| l.child(p).unwrap())
    }

    fn stick() -> AreaId {
        AreaId::Drive("usb0".into())
    }

    /// "Documents" with the folder `Reise` and the file `a.txt`, a stick and a disk to read.
    fn state() -> State {
        let places = vec![AreaId::Documents, AreaId::Downloads];
        let mut s = State::new(places, true, Loc::root(AreaId::Documents));
        let item = |name: &str, kind| Item {
            entry: Entry {
                name: name.into(),
                kind,
                size: 1,
                modified: 0,
                mode: 0,
            },
            trashed: None,
            thumb: None,
        };
        s.items = vec![item("Reise", Kind::Folder), item("a.txt", Kind::File)];
        let drive = |area, read_only| Drive {
            area,
            read_only,
            ..Drive::default()
        };
        let disk = AreaId::Drive("disk".into());
        s.drives = vec![drive(stick(), false), drive(disk, true)];
        s
    }

    fn job(s: &State, items: &[Loc], target: Target) -> Option<JobKind> {
        match dropped(s, items.to_vec(), &target).as_slice() {
            [Effect::Job(job)] => Some(job.clone()),
            [] => None,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_drop_moves_on_one_drive_and_copies_to_another() {
        let s = state();
        let a = at(AreaId::Documents, &["a.txt"]);
        let into = at(AreaId::Documents, &["Reise"]);
        let one = [a.clone()];
        let moved = |to| Some(JobKind::Move(one.to_vec(), to, Policy::Ask));
        assert_eq!(job(&s, &one, Target::Item("Reise".into())), moved(into));
        let downloads = Loc::root(AreaId::Downloads);
        assert_eq!(job(&s, &one, Target::Place(1)), moved(downloads));
        let copied = |items: &[Loc], to| Some(JobKind::Copy(items.to_vec(), to, Policy::Ask));
        assert_eq!(
            job(&s, &one, Target::Drive(0)),
            copied(&one, Loc::root(stick()))
        );
        let from_stick = [at(stick(), &["b.txt"])];
        let here = Loc::root(AreaId::Documents);
        assert_eq!(
            job(&s, &from_stick, Target::Side(false)),
            copied(&from_stick, here)
        );
        assert_eq!(
            job(&s, &one, Target::TrashPlace),
            Some(JobKind::Trash(one.to_vec()))
        );
    }

    #[test]
    fn a_drop_that_would_change_nothing_or_cannot_be_does_nothing() {
        let mut s = state();
        let a = at(AreaId::Documents, &["a.txt"]);
        let folder = at(AreaId::Documents, &["Reise"]);
        // its own folder, a file, itself, a drive that is only read
        assert_eq!(job(&s, from_ref(&a), Target::Side(false)), None);
        assert_eq!(
            job(&s, from_ref(&folder), Target::Item("a.txt".into())),
            None
        );
        assert_eq!(
            job(&s, from_ref(&folder), Target::Item("Reise".into())),
            None
        );
        assert_eq!(job(&s, from_ref(&a), Target::Drive(1)), None);
        assert!(!takes(&s, &Target::Drive(1)) && takes(&s, &Target::Drive(0)));
        s.folder = folder.child("2026").unwrap();
        assert_eq!(job(&s, &[folder], Target::Side(false)), None, "into itself");
        // nothing while a question is open
        s.dialog = Some(crate::model::Dialog::ConfirmEmpty);
        assert!(!takes(&s, &Target::Place(1)));
        assert_eq!(job(&s, &[a], Target::Place(1)), None);
    }

    #[test]
    fn what_travels_between_windows_is_checked_like_a_typed_name() {
        let items = [
            at(AreaId::Documents, &["عقود", "a b.txt"]),
            at(stick(), &["b.txt"]),
        ];
        assert_eq!(read(&write(&items)).unwrap(), items);
        for bad in [
            "",
            "documents:",
            "documents:../home/x",
            "trash:x",
            "nowhere:x",
            "documents:a\nx",
            "/etc/passwd",
        ] {
            assert_eq!(read(bad.as_bytes()), None, "{bad:?}");
        }
        assert_eq!(read(&[0xFF, 0xFE]), None);
        let many = vec!["documents:a"; MAX_ITEMS + 1].join("\n");
        assert_eq!(read(many.as_bytes()), None);
    }
}
