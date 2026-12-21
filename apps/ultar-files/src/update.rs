//! Clicks, keys and finished jobs → state changes and effects. No input/output here: the
//! app executes the returned [`Effect`]s.

use crate::action::{Command, Effect, Target};
use crate::fs::copy::Policy;
use crate::fs::{AreaId, FsError, Kind, Loc};
use crate::model::{file_kind, Dialog, FileKind, JobKind, Notice, SortKey, State, ViewMode};
use ultar_i18n::collation::collation_key;
use ultar_ui::event::{ActionKind, Key, Modifiers};

pub use crate::update_jobs::{ejected, job_done};

/// Shows `loc`: remembered in the history, selection and search reset.
pub fn go(s: &mut State, loc: Loc) -> Vec<Effect> {
    s.over.page = crate::overview::Page::Folder;
    if loc != s.folder {
        let from = std::mem::replace(&mut s.folder, loc);
        s.history.visit(from);
    }
    enter(s)
}

fn enter(s: &mut State) -> Vec<Effect> {
    s.over.page = crate::overview::Page::Folder;
    s.selected.clear();
    s.search.query.clear();
    s.search.hits = None;
    s.error = None;
    vec![Effect::Reload]
}

/// `files.back`.
pub fn back(s: &mut State) -> Vec<Effect> {
    // from the start page or "This device" back to the folder
    if s.over.page != crate::overview::Page::Folder {
        return enter(s);
    }
    let Some(to) = s.history.back.pop() else {
        return Vec::new();
    };
    let from = std::mem::replace(&mut s.folder, to);
    s.history.forward.push(from);
    enter(s)
}

/// `files.forward`.
pub fn forward(s: &mut State) -> Vec<Effect> {
    let Some(to) = s.history.forward.pop() else {
        return Vec::new();
    };
    let from = std::mem::replace(&mut s.folder, to);
    s.history.back.push(from);
    enter(s)
}

/// The items shown, in order: search applied, folders first, then by the sort key.
pub fn visible(s: &State) -> Vec<usize> {
    visible_of(&s.items, s.search.hits.as_deref(), s.look.sort)
}

/// [`visible`] of any list of items (also those of the other side).
pub fn visible_of(
    items: &[crate::model::Item],
    hits: Option<&[String]>,
    (key, ascending): (SortKey, bool),
) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..items.len())
        .filter(|&i| hits.is_none_or(|h| h.contains(&items[i].entry.name)))
        .collect();
    idx.sort_by(|&a, &b| {
        let (ea, eb) = (&items[a].entry, &items[b].entry);
        let folders = (eb.kind == Kind::Folder).cmp(&(ea.kind == Kind::Folder));
        let by = match key {
            SortKey::Name => std::cmp::Ordering::Equal,
            SortKey::Size => ea.size.cmp(&eb.size),
            SortKey::Modified => ea.modified.cmp(&eb.modified),
            SortKey::Kind => file_kind(ea).cmp(&file_kind(eb)),
        };
        let by = by.then_with(|| collation_key(&ea.name).cmp(&collation_key(&eb.name)));
        folders.then(if ascending { by } else { by.reverse() })
    });
    idx
}

/// A click or other action on a node with meaning `target`. `key_input`: the action came
/// from a key press (Enter on an item opens it; a click only selects).
pub fn action(s: &mut State, target: &Target, kind: &ActionKind, key_input: bool) -> Vec<Effect> {
    if let Some(effects) = crate::panes::action(s, target, kind) {
        return effects;
    }
    if let Some(effects) = page_action(s, target, kind) {
        return effects;
    }
    match (target, kind) {
        (Target::Back, ActionKind::Activated) => back(s),
        (Target::Forward, ActionKind::Activated) => forward(s),
        (Target::Place(i), ActionKind::Activated) => match s.places.get(*i).cloned() {
            Some(area) => go(s, Loc::root(area)),
            None => Vec::new(),
        },
        (Target::Drive(i), ActionKind::Activated) => match s.drives.get(*i) {
            Some(d) => {
                let root = Loc::root(d.area.clone());
                go(s, root)
            }
            None => Vec::new(),
        },
        (Target::Eject(i), ActionKind::Activated) => s
            .drives
            .get(*i)
            .map(|d| vec![Effect::Eject(d.id.clone())])
            .unwrap_or_default(),
        (Target::TrashPlace, ActionKind::Activated) if s.places.trash => {
            go(s, Loc::root(AreaId::Trash))
        }
        (Target::PickOk, ActionKind::Activated) => match crate::pick::target(s) {
            Some(loc) => vec![Effect::Picked(Some(loc))],
            None => Vec::new(),
        },
        (Target::PickCancel, ActionKind::Activated) => vec![Effect::Picked(None)],
        (Target::NewFolder, ActionKind::Activated) => command(s, Command::NewFolder),
        (Target::EmptyTrash, ActionKind::Activated) => command(s, Command::EmptyTrash),
        (Target::ViewMode, ActionKind::Activated) => {
            s.look.view = match s.look.view {
                ViewMode::Grid => ViewMode::List,
                ViewMode::List => ViewMode::Grid,
            };
            Vec::new()
        }
        // a click on a column header of the list: the table is the node of the items
        (Target::Items, ActionKind::Sorted(column, ascending)) => {
            let key = [
                SortKey::Name,
                SortKey::Size,
                SortKey::Modified,
                SortKey::Kind,
            ];
            s.look.sort = (key.get(*column).copied().unwrap_or_default(), *ascending);
            Vec::new()
        }
        _ => item_or_dialog(s, target, kind, key_input),
    }
}

/// The items, the dialogs and the job bar.
fn item_or_dialog(
    s: &mut State,
    target: &Target,
    kind: &ActionKind,
    key_input: bool,
) -> Vec<Effect> {
    if let Some(effects) = foreign_action(s, target, kind) {
        return effects;
    }
    match (target, kind) {
        (Target::Item(name), ActionKind::DoubleActivated) => open_item(s, name),
        (Target::Item(name), ActionKind::Activated) if key_input => {
            s.selected = vec![name.clone()];
            open_item(s, name)
        }
        (Target::Item(name), ActionKind::Activated) => {
            s.selected = vec![name.clone()];
            Vec::new()
        }
        (_, ActionKind::MenuChosen(id)) => match (send_target(s, *id), send_drive(s, *id)) {
            (Some(device), _) => send_to_device(s, &device),
            (None, Some(effects)) => effects,
            (None, None) => Command::from_id(*id)
                .map(|c| command(s, c))
                .unwrap_or_default(),
        },
        (Target::DialogOk, ActionKind::Activated) => dialog_ok(s, Policy::Replace),
        (Target::DialogAlt, ActionKind::Activated) => dialog_ok(s, Policy::KeepBoth),
        (Target::DialogCancel, ActionKind::Activated | ActionKind::Closed) => {
            s.dialog = None;
            Vec::new()
        }
        (Target::PeekEntry(i), ActionKind::Activated) => {
            let Some(Dialog::Contents(archive, listing)) = &s.dialog else {
                return Vec::new();
            };
            match listing.entries.get(*i).filter(|e| !e.folder) {
                Some(e) => {
                    let effect = Effect::ExtractOne(archive.clone(), e.path.clone());
                    s.dialog = None;
                    vec![effect]
                }
                None => Vec::new(),
            }
        }
        (Target::JobCancel, ActionKind::Activated) => {
            if let Some(job) = &s.job {
                job.cancel.cancel();
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The text of the search field changed (`files.search`).
pub fn search(s: &mut State, text: &str) -> Vec<Effect> {
    let text: String = text.chars().take(crate::fs::search::MAX_QUERY).collect();
    if text == s.search.query {
        return Vec::new();
    }
    s.search.query = text;
    // the search everywhere shows its hits instead of the folder while there is a text
    if s.over.everywhere {
        let page = &mut s.over.page;
        if s.search.query.trim().is_empty() {
            if *page == crate::overview::Page::Found {
                *page = crate::overview::Page::Folder;
            }
        } else {
            *page = crate::overview::Page::Found;
        }
    }
    vec![Effect::Reload]
}

/// The selection of the item list changed (toolkit multi-selection: Ctrl, Shift).
pub fn select(s: &mut State, names: Vec<String>) {
    s.selected = names;
}

/// Opens an item: a folder here, a file with its default app (`launcher.start`).
pub fn open_item(s: &mut State, name: &str) -> Vec<Effect> {
    let Some(item) = s.item(name).cloned() else {
        return Vec::new();
    };
    let Ok(loc) = s.folder.child(name) else {
        return Vec::new();
    };
    if s.in_trash() {
        s.dialog = Some(Dialog::Properties(loc));
        return Vec::new();
    }
    match file_kind(&item.entry) {
        FileKind::Folder => go(s, loc),
        FileKind::Link => {
            s.dialog = Some(Dialog::Failed(FsError::Link, 1));
            Vec::new()
        }
        // A picker never opens or installs a file (a file request takes it).
        _ if s.outside.pick.is_some() => crate::pick::open(s, name),
        // An archive opens as a new folder beside it with what it holds.
        _ if crate::fs::archive::format_of(name).is_some() => {
            s.selected = vec![name.to_owned()];
            command(s, Command::Extract)
        }
        // A package of another system goes to the install sheet (the service reads it).
        _ if crate::foreign::is_installable_name(name) => install_sheet(s, name, &loc),
        // A file opens with its default app: the launcher resolves the URI through
        // apps.default.* (Effect::Open); "no app" is said when none is installed for it.
        _ => vec![Effect::Open {
            uri: crate::uri::of_loc(&loc),
            name: name.to_owned(),
        }],
    }
}

/// Opens the install sheet for the package `name` at `loc` and asks the service about it.
fn install_sheet(s: &mut State, name: &str, loc: &Loc) -> Vec<Effect> {
    let Some(path) = crate::foreign::host_path(loc, &s.drives) else {
        s.notice = Some(notice_of("files.notice.open_failed", name));
        return Vec::new();
    };
    let sheet = crate::foreign::Sheet::new(name, path.clone());
    s.dialog = Some(Dialog::Foreign(Box::new(sheet)));
    vec![Effect::ForeignInspect(path)]
}

/// Clicks inside the install sheet; `None` when the action is not about it.
fn foreign_action(s: &mut State, target: &Target, kind: &ActionKind) -> Option<Vec<Effect>> {
    let Some(Dialog::Foreign(sheet)) = &mut s.dialog else {
        return None;
    };
    match (target, kind) {
        (Target::ForeignInternet, ActionKind::Toggled(on)) => sheet.set_internet(*on),
        (Target::ForeignLan, ActionKind::Toggled(on)) => sheet.set_lan(*on),
        (Target::ForeignFolder(word), ActionKind::Toggled(on)) => sheet.set_folder(word, *on),
        (Target::DialogOk, ActionKind::Activated) => return Some(foreign_ok(s)),
        (Target::DialogCancel, ActionKind::Activated | ActionKind::Closed) => {
            // closing a running installation hides the sheet; the job goes on and its end
            // is said in a notice
            if let Some(job) = sheet.job() {
                s.outside.foreign_job = Some((job, sheet.file.clone()));
            }
            s.dialog = None;
        }
        _ => return None,
    }
    Some(Vec::new())
}

fn foreign_ok(s: &mut State) -> Vec<Effect> {
    let Some(Dialog::Foreign(sheet)) = &mut s.dialog else {
        return Vec::new();
    };
    if let crate::foreign::Phase::Done(apps) = &sheet.phase {
        let app = apps.first().cloned();
        s.dialog = None;
        return app.map(Effect::StartApp).into_iter().collect();
    }
    if sheet.start() {
        return vec![Effect::ForeignInstall];
    }
    Vec::new()
}

/// What the service for apps from other systems answered; `true` when the window changes.
pub fn foreign_event(s: &mut State, event: crate::service::ForeignEvent) -> bool {
    use crate::foreign::Phase;
    use crate::service::ForeignEvent as E;
    let sheet = match &mut s.dialog {
        Some(Dialog::Foreign(sheet)) => Some(sheet),
        _ => None,
    };
    match (event, sheet) {
        (E::Inspected(a), Some(sh)) if sh.phase == Phase::Reading => sh.inspected(a),
        (E::Started(a), Some(sh)) if sh.phase == Phase::Starting => sh.started(a),
        (E::Progress(p), Some(sh)) if sh.job() == Some(p.job) => {
            sh.progress(&p);
        }
        (E::Progress(p), _) => return background_job(s, &p),
        _ => return false,
    }
    true
}

/// A step of an installation whose sheet was closed: its end is said in a notice.
fn background_job(s: &mut State, p: &ultar_bus::messages::foreign::Progress) -> bool {
    use ultar_bus::messages::foreign::Step;
    let Some((job, name)) = s.outside.foreign_job.clone() else {
        return false;
    };
    let key = match p.step {
        _ if job != p.job => return false,
        Step::Done => "files.notice.installed",
        Step::Cancelled => "files.notice.install_cancelled",
        Step::Failed(_) => "files.notice.install_failed",
        _ => return false,
    };
    s.outside.foreign_job = None;
    s.notice = Some(notice_of(key, &name));
    true
}

/// A notice about one item (no undo).
pub fn notice_of(key: &'static str, name: &str) -> Notice {
    notice(key, 1, name, false)
}

pub(crate) fn notice(key: &'static str, count: usize, name: &str, undo: bool) -> Notice {
    Notice {
        key,
        count: count as i64,
        name: name.to_owned(),
        undo,
    }
}

/// "Send to ▸ device" (board ExplorerSendTo, B9): every selected plain file goes to the
/// paired device `device` (the mesh takes files, a folder is left out). Nothing in the trash,
/// and never from a picker window, which answers its request and does nothing else.
pub fn send_to_device(s: &State, device: &str) -> Vec<Effect> {
    if device.is_empty() {
        return Vec::new();
    }
    sendable(s)
        .into_iter()
        .map(|item| Effect::SendToDevice {
            item,
            device: device.to_owned(),
        })
        .collect()
}

/// The selected plain files "Send to" offers to a device now (not in the trash, not in a
/// picker window).
pub fn sendable(s: &State) -> Vec<Loc> {
    if s.in_trash() || s.outside.pick.is_some() {
        return Vec::new();
    }
    s.selected
        .iter()
        .filter(|n| {
            s.item(n)
                .is_some_and(|i| i.entry.kind == crate::fs::Kind::File)
        })
        .filter_map(|n| s.folder.child(n).ok())
        .collect()
}

/// The drives "Send to" offers for the selection: removable drives other than the one shown.
pub fn send_drives(s: &State) -> Vec<usize> {
    if s.in_trash() || s.outside.pick.is_some() || s.selected.is_empty() {
        return Vec::new();
    }
    (0..s.drives.len())
        .filter(|i| !s.drives[*i].internal && s.drives[*i].area != s.folder.area)
        .collect()
}

/// The entry `id` of "Send to ▸" that names a drive: the selection is copied to its top.
fn send_drive(s: &State, id: u32) -> Option<Vec<Effect>> {
    let index = usize::try_from(id.checked_sub(crate::action::SEND_DRIVE)?).ok()?;
    if index >= (crate::action::SEND_DRIVE - crate::action::SEND_TARGET) as usize {
        return None;
    }
    let drive = send_drives(s).into_iter().find(|i| *i == index)?;
    let to = Loc::root(s.drives[drive].area.clone());
    Some(vec![Effect::Job(JobKind::Copy(
        s.selection(),
        to,
        Policy::Ask,
    ))])
}

/// The device of the entry `id` of the submenu of "Send to device".
fn send_target(s: &State, id: u32) -> Option<String> {
    let index = id.checked_sub(crate::action::SEND_TARGET)?;
    let device = s.outside.devices.get(usize::try_from(index).ok()?)?;
    Some(device.id.clone())
}

/// A command of a menu or shortcut.
pub fn command(s: &mut State, cmd: Command) -> Vec<Effect> {
    let sel = s.selection();
    let busy = s.job.is_some();
    match cmd {
        Command::Open => sel
            .first()
            .and_then(|l| l.name().map(str::to_owned))
            .map(|n| open_item(s, &n))
            .unwrap_or_default(),
        Command::Install if !s.in_trash() && s.outside.pick.is_none() => match sel.first() {
            Some(l) if l.name().is_some_and(crate::foreign::is_installable_name) => {
                let name = l.name().unwrap_or_default().to_owned();
                install_sheet(s, &name, l)
            }
            _ => Vec::new(),
        },
        Command::Copy | Command::Cut if !sel.is_empty() && !s.in_trash() => {
            s.edit.clipboard = Some((sel, cmd == Command::Cut));
            Vec::new()
        }
        Command::Paste if !busy && !s.in_trash() => match s.edit.clipboard.clone() {
            Some((items, true)) => {
                s.edit.clipboard = None;
                vec![Effect::Job(JobKind::Move(
                    items,
                    s.folder.clone(),
                    Policy::Ask,
                ))]
            }
            Some((items, false)) => vec![Effect::Job(JobKind::Copy(
                items,
                s.folder.clone(),
                Policy::Ask,
            ))],
            None => Vec::new(),
        },
        Command::Rename if sel.len() == 1 && !s.in_trash() => {
            s.dialog = sel.into_iter().next().map(Dialog::Rename);
            Vec::new()
        }
        Command::Trash if !busy && !sel.is_empty() && !s.in_trash() => {
            vec![Effect::Job(JobKind::Trash(sel))]
        }
        Command::Trash | Command::Purge if s.in_trash() && !s.selected.is_empty() => {
            s.dialog = Some(Dialog::ConfirmPurge(s.selected_ids()));
            Vec::new()
        }
        _ => command_rest(s, cmd, busy, sel),
    }
}

/// Properties, trash, new folder, selection, undo, eject.
fn command_rest(s: &mut State, cmd: Command, busy: bool, sel: Vec<Loc>) -> Vec<Effect> {
    match cmd {
        Command::Properties => {
            let target = sel.into_iter().next().unwrap_or_else(|| s.folder.clone());
            s.dialog = Some(Dialog::Properties(target));
            Vec::new()
        }
        Command::Restore if !busy && s.in_trash() && !s.selected.is_empty() => {
            vec![Effect::Job(JobKind::Restore(s.selected_ids()))]
        }
        Command::EmptyTrash if s.places.trash && !busy => {
            s.dialog = Some(Dialog::ConfirmEmpty);
            Vec::new()
        }
        Command::NewFolder if !s.in_trash() => vec![Effect::NewFolder(s.folder.clone())],
        Command::SelectAll => {
            s.selected = visible(s)
                .into_iter()
                .map(|i| s.items[i].entry.name.clone())
                .collect();
            Vec::new()
        }
        Command::Undo if !busy && s.edit.undo.can_undo() => vec![Effect::Job(JobKind::Undo)],
        Command::Extract | Command::Compress | Command::Peek if !busy && !s.in_trash() => {
            crate::update_jobs::archive_command(s, cmd, sel)
        }
        Command::Glance => match sel.into_iter().next() {
            Some(loc) if !s.in_trash() => vec![Effect::Glance(loc)],
            _ => Vec::new(),
        },
        Command::OpenInTab => match sel.into_iter().next() {
            Some(loc)
                if s.item(loc.name().unwrap_or_default())
                    .is_some_and(|i| i.entry.kind == Kind::Folder) =>
            {
                crate::panes::new_tab(s, Some(loc))
            }
            _ => Vec::new(),
        },
        Command::Format => {
            crate::update_jobs::format_command(s);
            Vec::new()
        }
        Command::Pin if !s.in_trash() && s.outside.pick.is_none() => vec![Effect::TogglePin],
        // the entry opens its submenu of devices; chosen itself (one device), it sends there
        Command::SendToDevice => match s.outside.devices.as_slice() {
            [one] => send_to_device(s, &one.id),
            _ => Vec::new(),
        },
        Command::Eject => match &s.folder.area {
            AreaId::Drive(_) => s
                .drives
                .iter()
                .find(|d| d.area == s.folder.area)
                .map(|d| vec![Effect::Eject(d.id.clone())])
                .unwrap_or_default(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn dialog_ok(s: &mut State, policy: Policy) -> Vec<Effect> {
    match s.dialog.take() {
        Some(Dialog::ConfirmEmpty) => vec![Effect::Job(JobKind::Empty)],
        Some(Dialog::ConfirmPurge(ids)) => vec![Effect::Job(JobKind::Purge(ids))],
        Some(Dialog::Conflict(job, _)) => match *job {
            JobKind::Copy(items, to, _) => vec![Effect::Job(JobKind::Copy(items, to, policy))],
            JobKind::Move(items, to, _) => vec![Effect::Job(JobKind::Move(items, to, policy))],
            _ => Vec::new(),
        },
        Some(Dialog::DriveBusy(id)) => vec![Effect::Eject(id)],
        // "Extract all" of the archive's contents (`files.peek.extract_all`)
        Some(Dialog::Contents(archive, _)) => vec![Effect::Unpack(archive)],
        // the danger button overwrites the whole drive, the other one only formats
        Some(Dialog::Format(id, name)) => {
            vec![Effect::Format(id, name, policy == Policy::Replace)]
        }
        _ => Vec::new(),
    }
}

/// The rename dialog was confirmed with `text`.
pub fn rename(s: &mut State, text: &str) -> Vec<Effect> {
    // the same field asks for the password of a locked archive (not trimmed, never empty)
    if let Some(Dialog::Password(archive, entry, _)) = s.dialog.clone() {
        if text.is_empty() {
            return Vec::new();
        }
        s.dialog = None;
        let job = match entry {
            Some(path) => JobKind::ExtractOne(archive, path, Some(text.to_owned())),
            None => JobKind::Unlock(archive, text.to_owned()),
        };
        return vec![Effect::Job(job)];
    }
    let Some(Dialog::Rename(loc)) = s.dialog.clone() else {
        return Vec::new();
    };
    let text = text.trim();
    if loc.name() == Some(text) {
        s.dialog = None;
        return Vec::new();
    }
    if crate::fs::check_name(text).is_err() {
        return Vec::new(); // the view shows the error under the field
    }
    s.dialog = None;
    vec![Effect::Rename(loc, text.to_owned())]
}

/// Keys that are shortcuts before the widgets see them (the widgets would move focus with
/// them): Alt with an arrow.
pub fn is_shortcut(event: &ultar_ui::event::Event) -> bool {
    use Key::{ArrowLeft as Back, ArrowRight as Ahead, ArrowUp as Up}; // physical
    let ultar_ui::event::Event::Key { key, modifiers: m } = *event else {
        return false;
    };
    matches!(key, Back | Ahead | Up) && m.alt && !m.ctrl || crate::panes::is_shortcut(key, m)
}

/// Keys the widgets did not use: the shortcuts of Files.
pub fn key(s: &mut State, key: Key, m: Modifiers) -> Vec<Effect> {
    if let Some(effects) = crate::panes::key(s, key, m) {
        return effects;
    }
    let ctrl = m.ctrl && !m.alt;
    match key {
        Key::Char(c) if ctrl => match (c.to_ascii_lowercase(), m.shift) {
            ('c', false) => command(s, Command::Copy),
            ('x', false) => command(s, Command::Cut),
            ('v', false) => command(s, Command::Paste),
            ('z', false) => command(s, Command::Undo),
            ('a', false) => command(s, Command::SelectAll),
            ('n', true) => command(s, Command::NewFolder),
            ('1', false) => set_view(s, ViewMode::Grid),
            ('2', false) => set_view(s, ViewMode::List),
            ('r', false) => reload(s),
            // the search field, as in other file managers (Ctrl+L: the place)
            ('f', false) | ('l', false) => vec![Effect::FocusSearch],
            _ => Vec::new(),
        },
        Key::F(5) if !m.command() => reload(s),
        Key::F(2) if !m.command() => command(s, Command::Rename),
        Key::Delete if !m.command() => command(s, Command::Trash),
        Key::ArrowLeft if m.alt => back(s), // physical: Alt+Left is back in every language
        Key::ArrowRight if m.alt => forward(s), // physical
        Key::ArrowUp if m.alt => up(s),
        Key::Backspace if !m.command() => up(s),
        Key::Escape if !s.search.query.is_empty() => {
            s.search.query.clear();
            s.search.hits = None;
            vec![Effect::Reload, Effect::FocusItems]
        }
        Key::Escape => {
            s.selected.clear();
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// F5 / Ctrl+R: read the folder again (a search is run again on the new list).
fn reload(s: &mut State) -> Vec<Effect> {
    if s.job.is_some() {
        return Vec::new();
    }
    vec![Effect::Reload, Effect::FocusItems]
}

fn set_view(s: &mut State, view: ViewMode) -> Vec<Effect> {
    s.look.view = view;
    Vec::new()
}

fn up(s: &mut State) -> Vec<Effect> {
    match s.folder.parent() {
        Some(parent) => go(s, parent),
        None => Vec::new(),
    }
}

/// The clicks of the start page, "This device", the search everywhere and the preview pane
/// (boards ExplorerStart, ExplorerDevice, CompactExplorer).
fn page_action(s: &mut State, target: &Target, kind: &ActionKind) -> Option<Vec<Effect>> {
    use crate::overview::{self, Page};
    let activated = matches!(kind, ActionKind::Activated | ActionKind::DoubleActivated);
    Some(match target {
        Target::StartPage if activated => overview::show(s, Page::Start),
        Target::DevicePage if activated => overview::show(s, Page::Device),
        Target::Pin(i) if activated => {
            let loc = s.over.start.pins.get(*i)?.clone();
            go(s, loc)
        }
        Target::Recent(i) if activated => {
            let loc = s.over.start.recent.get(*i)?.0.clone();
            vec![Effect::Open {
                uri: crate::uri::of_loc(&loc),
                name: loc.name().unwrap_or_default().to_owned(),
            }]
        }
        Target::Volume(i) if activated => {
            let root = s.over.storages.get(*i)?.root.clone();
            go(s, Loc::root(root))
        }
        Target::Hit(i) if activated => {
            let (loc, folder) = s.over.found.get(*i)?.clone();
            overview::reveal(s, &loc, folder)
        }
        Target::Preview if activated => {
            s.over.preview = !s.over.preview;
            Vec::new()
        }
        Target::PreviewOpen if activated => match s.selected.as_slice() {
            [name] => {
                let name = name.clone();
                open_item(s, &name)
            }
            _ => Vec::new(),
        },
        Target::Scope => match kind {
            ActionKind::Selected(i) => {
                s.over.everywhere = *i == 1;
                if s.over.everywhere && !s.search.query.is_empty() {
                    s.over.page = Page::Found;
                } else if s.over.page == Page::Found {
                    s.over.page = Page::Folder;
                }
                vec![Effect::Reload]
            }
            _ => return None,
        },
        Target::ActivateSide if activated => crate::panes::switch_side(s),
        _ => return None,
    })
}
