//! Executing effects and following background work (part of [`crate::app::App`]).

use crate::action::Target;
use crate::action::{Command, Effect};
use crate::app::{running, App};
use crate::fs::copy::Cancel;
use crate::fs::undo::Undo;
use crate::fs::{free_name, Fs, FsError, Loc};
use crate::jobs::{self, JobMsg};
use crate::model::{Dialog, JobKind, Notice, Offer, State};
use crate::service::bus::STORE;
use crate::service::PortError;
use crate::update;
use crate::uri::UriAction;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Menu, MenuItem, MAX_MENU_ITEMS};

/// Menu ids of the compact places menu start here.
pub(crate) const PLACES_MENU: u32 = 1000;

impl App {
    /// Executes effects of the update functions.
    pub fn apply(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Reload => self.reload(),
                Effect::Glance(loc) => {
                    let look = crate::glance::of(&self.fs, &loc);
                    self.state.dialog = Some(crate::model::Dialog::Glance(loc, Box::new(look)));
                }
                Effect::ScanText(loc) => self.scan_text(loc),
                Effect::Job(kind) => self.start_job(kind),
                Effect::Launch { app, uri } => self.launch(&app, &uri),
                Effect::Open { uri, name } => self.open_default(&uri, &name),
                Effect::Eject(id) => {
                    let done = self.ports.volumes.eject(&id).map_err(|_| FsError::Busy);
                    let more = update::ejected(&mut self.state, &id, done);
                    if !more.is_empty() {
                        self.apply(more);
                    }
                }
                Effect::Unlock(id) => self.unlock(id),
                Effect::NewFolder(folder) => self.new_folder(&folder),
                Effect::Rename(loc, name) => self.rename(&loc, &name),
                Effect::FocusItems | Effect::FocusSearch => {}
                Effect::ForeignInspect(path) => self.ports.foreign.inspect(&path),
                Effect::ForeignInstall => self.foreign_install(),
                Effect::Picked(loc) => self.picked(loc),
                Effect::PickedAll(files) => self.picked_all(&files),
                Effect::SendToDevice { item, device } => self.send_item(&item, &device),
                Effect::Outer(want) => self.outer(want),
                Effect::Peek(archive) => self.peek(archive),
                Effect::Unpack(archive) => self.unpack(archive, None),
                Effect::TogglePin => self.toggle_pin(),
                Effect::ExtractOne(archive, path, into) => {
                    self.unpack(archive, Some((path, Some(into))));
                }
                Effect::Format(id, name, wipe) => {
                    // it keeps the label it has – never the name it is only shown with
                    let drive = self.state.drives.iter().find(|d| d.id == id);
                    let label = drive.map(|d| d.label.clone()).unwrap_or_default();
                    let started = self.ports.volumes.format(&id, &label, wipe);
                    let started = started.unwrap_or(false);
                    let more =
                        crate::update_jobs::format_started(&mut self.state, &id, &name, started);
                    if !more.is_empty() {
                        self.apply(more);
                    }
                }
                Effect::StartApp(app) => {
                    if self.ports.launcher.start(&app, None).is_err() {
                        self.state.notice =
                            Some(update::notice_of("files.notice.open_failed", &app));
                    }
                }
            }
        }
    }

    /// The action a URI asked for (`?action=`, the desktop's menus): a new folder in the
    /// folder shown; for an item, its folder is shown with the item selected and the command
    /// runs (the rename dialog, the trash with undo, the properties) – or nothing but that
    /// ("Show in folder"). An area itself only shows its properties.
    pub(crate) fn uri_action(&mut self, action: UriAction) -> Vec<Effect> {
        let cmd = match action {
            UriAction::NewFolder => return update::command(&mut self.state, Command::NewFolder),
            UriAction::Device => {
                use crate::overview::{show, Page};
                return show(&mut self.state, Page::Device);
            }
            UriAction::Rename => Some(Command::Rename),
            UriAction::Trash => Some(Command::Trash),
            UriAction::Properties => Some(Command::Properties),
            UriAction::Send | UriAction::Show => None,
        };
        let item = self.state.folder.clone();
        if let (Some(parent), Some(name)) = (item.parent(), item.name()) {
            let name = name.to_owned();
            // (what is asked for by name is shown)
            self.state.sides.over.hidden |= name.starts_with('.');
            self.state.folder = parent;
            self.reload();
            if self.state.item(&name).is_none() {
                if action == UriAction::Show {
                    self.state.notice = Some(update::notice_of("files.notice.gone", &name));
                }
                return Vec::new();
            }
            self.state.selected = vec![name];
        }
        let Some(cmd) = cmd else {
            // nothing is sent by an address: Files shows the targets, the person chooses
            let outside = &mut self.state.outside;
            match action {
                UriAction::Send => outside.offer = Offer::Wanted,
                _ => outside.reveal = true,
            }
            return Vec::new();
        };
        update::command(&mut self.state, cmd)
    }

    /// Looks into an archive and shows what it holds; nothing is unpacked.
    fn peek(&mut self, archive: Loc) {
        match crate::fs::archive_more::list(&self.fs, &archive) {
            Ok(listing) => {
                self.state.dialog =
                    Some(crate::model::Dialog::Contents(archive, Box::new(listing)));
            }
            Err(_) => {
                let name = archive.name().unwrap_or_default();
                self.state.notice = Some(update::notice_of("files.notice.unreadable", name));
            }
        }
    }

    /// Answers the picker's request once: the place (or `None`, cancelled), then the window
    /// is done. A place the device's services could not see is not handed over.
    fn picked(&mut self, loc: Option<Loc>) {
        let Some(pick) = self.state.outside.pick.clone() else {
            return;
        };
        // a choice the window asked for itself (where an extracted file goes)
        if let Some(local) = pick.local {
            self.state.outside.pick = None;
            let more = loc.map(|to| crate::pick::local_chosen(local, to));
            if let Some(more) = more {
                self.apply(more);
            }
            return;
        }
        if self.done {
            return;
        }
        // the only way here with a file that is there is the answer "Replace"
        let replace = loc
            .as_ref()
            .is_some_and(|loc| crate::pick::replaces(&self.state, loc));
        let choice = loc.as_ref().map(|loc| self.choice_of(loc));
        if choice == Some(None) {
            self.state.dialog = Some(Dialog::Failed(FsError::NotFound, 1));
            return;
        }
        let choice = choice.flatten();
        let answer = ultar_bus::messages::filepick::Picked {
            ticket: pick.ticket,
            choice,
            replace,
        };
        match self.ports.pick.picked(answer) {
            Ok(()) => self.done = true,
            // cancelling always closes; a choice nobody heard stays on the screen
            Err(_) if loc.is_none() => self.done = true,
            Err(e) => self.state.dialog = Some(port_failed(e)),
        }
    }

    /// How `loc` is named in an answer; `None`: the device's services could not see it.
    fn choice_of(&self, loc: &Loc) -> Option<ultar_bus::messages::filepick::Choice> {
        let shown = crate::view::area_name(&self.state, &loc.area, self.ui.translator());
        crate::pick::choice(loc, &self.state.drives, &shown)
    }

    /// Answers a request for several files: one answer each, then the one without a choice
    /// that ends it (`filepick::Purpose::Several`).
    fn picked_all(&mut self, files: &[Loc]) {
        let ticket = self.state.outside.pick.as_ref().map(|p| p.ticket.clone());
        let Some(ticket) = ticket.filter(|_| !self.done) else {
            return;
        };
        let choices: Option<Vec<_>> = files.iter().map(|f| self.choice_of(f)).collect();
        let Some(choices) = choices else {
            self.state.dialog = Some(Dialog::Failed(FsError::NotFound, files.len()));
            return;
        };
        for choice in choices.into_iter().map(Some).chain([None]) {
            let answer = ultar_bus::messages::filepick::Picked {
                ticket: ticket.clone(),
                choice,
                replace: false,
            };
            if let Err(e) = self.ports.pick.picked(answer) {
                self.state.dialog = Some(port_failed(e));
                return;
            }
        }
        self.done = true;
    }

    /// Unpacks `archive` – all of it, or the one `entry` into its folder (boards
    /// ArchivePeek, ArchivePassword); a locked archive asks for its password first.
    fn unpack(&mut self, archive: Loc, entry: Option<(String, Option<Loc>)>) {
        if crate::fs::archive_more::locked(&self.fs, &archive) {
            self.state.dialog = Some(crate::model::Dialog::Password(archive, entry, false));
            return;
        }
        let job = match entry {
            None => JobKind::Extract(archive),
            Some((path, into)) => JobKind::ExtractOne(archive, path, None, into),
        };
        self.apply(vec![Effect::Job(job)]);
    }

    /// Offers `item` – the file the person chose here, or each file in the folder the
    /// person chose (board ExplorerSendTo) – to the paired device. The mesh gets no place:
    /// the launcher makes a ticket for each one file, good once.
    fn send_item(&mut self, item: &Loc, device: &str) {
        let mut files = Vec::new();
        files_in(&self.fs, item, SEND_DEPTH, &mut files);
        let mut sent = Ok(!files.is_empty());
        for file in &files {
            let place = crate::pick::host_path(file, &self.state.drives);
            sent = place
                .ok_or(PortError::Refused)
                .and_then(|place| self.ports.mesh.send(&place, device));
            if !matches!(sent, Ok(true)) {
                break;
            }
        }
        let key = match sent {
            Ok(true) => "files.notice.sent",
            Ok(false) if files.is_empty() => "files.notice.send_failed",
            Ok(false) => "files.notice.send_no_device",
            Err(_) => "files.notice.send_failed",
        };
        let name = item.name().unwrap_or_default();
        self.state.notice = Some(update::notice_of(key, name));
    }

    /// Hands the open sheet's file and choices to the service.
    fn foreign_install(&mut self) {
        if let Some(Dialog::Foreign(sheet)) = &self.state.dialog {
            let (path, choices) = (sheet.path.clone(), sheet.choices.clone());
            self.ports.foreign.install(&path, choices);
        }
    }

    /// Takes the answers of the service for apps from other systems; `true` when the window
    /// changes.
    fn poll_foreign(&mut self) -> bool {
        let mut changed = false;
        for e in self.ports.foreign.poll() {
            changed |= update::foreign_event(&mut self.state, e);
        }
        // a missing component: the Store opens at its page (once), the sheet says why
        let page = match &mut self.state.dialog {
            Some(Dialog::Foreign(sheet)) => sheet.store_page.take(),
            _ => None,
        };
        if let Some(page) = page {
            let _ = self.ports.launcher.open(STORE, &page, None);
            changed = true;
        }
        changed
    }

    /// Opens a file with its default app: the launcher resolves the URI through
    /// `apps.default.*`; no installed app for it says so, a service that cannot is a dialog.
    fn open_default(&mut self, uri: &str, name: &str) {
        match self.ports.launcher.resolve(uri) {
            Ok(Some(app)) => {
                self.remember_open(uri);
                self.launch(&app, uri)
            }
            Ok(None) => {
                self.state.notice = Some(Notice {
                    key: "files.notice.no_app",
                    count: 1,
                    name: name.to_owned(),
                    undo: false,
                });
            }
            Err(e) => self.state.dialog = Some(port_failed(e)),
        }
    }

    fn launch(&mut self, app: &str, uri: &str) {
        // a failed start is about the app, never about this place: no permission dialog
        let name = crate::uri::name_of(uri);
        match self.ports.launcher.open(app, uri, None) {
            Ok(()) => {}
            Err(PortError::NotInstalled) => {
                // The Store offers to install the missing app.
                let page = format!("store://app/{app}");
                if self.ports.launcher.open(STORE, &page, None).is_err() {
                    self.state.notice = Some(update::notice_of("files.notice.no_app", &name));
                }
            }
            Err(_) => {
                self.state.notice = Some(update::notice_of("files.notice.open_failed", &name));
            }
        }
    }

    fn new_folder(&mut self, folder: &Loc) {
        let base = self.ui.translator().t("files.new_folder_name").into_owned();
        let fs = self.fs.clone();
        let free = free_name(&base, |n| folder.child(n).is_ok_and(|c| fs.exists(&c)));
        let made = free.ok_or(FsError::Exists).and_then(|n| {
            let loc = folder.child(&n)?;
            fs.mkdir(&loc).map(|()| loc)
        });
        match made {
            Ok(loc) => {
                self.state.edit.undo.push(Undo::Created(loc.clone()));
                self.reload();
                self.state.selected = loc.name().map(|n| vec![n.to_owned()]).unwrap_or_default();
                self.state.dialog = Some(Dialog::Rename(loc));
            }
            Err(e) => self.state.dialog = Some(Dialog::Failed(e, 1)),
        }
    }

    fn rename(&mut self, loc: &Loc, name: &str) {
        let to = loc
            .parent()
            .ok_or(FsError::BadName)
            .and_then(|p| p.child(name));
        // a rename where the kernel can, else copy and delete (folders on the Ultar kernel)
        let fs = self.fs.clone();
        let mut sink = |_| {};
        let mut job = crate::fs::copy::Job::new(&fs, Cancel::default(), &mut sink);
        match to.and_then(|to| job.move_as(loc, &to).map(|()| to)) {
            Ok(to) => {
                self.state
                    .edit
                    .undo
                    .push(Undo::Renamed(loc.clone(), to.clone()));
                self.reload();
                self.state.selected = vec![name.to_owned()];
            }
            Err(e) => self.state.dialog = Some(Dialog::Failed(e, 1)),
        }
    }

    fn start_job(&mut self, kind: JobKind) {
        if self.state.job.is_some() {
            return;
        }
        let step = if kind == JobKind::Undo {
            match self.state.edit.undo.pop() {
                Some(s) => Some(s),
                None => return,
            }
        } else {
            None
        };
        let cancel = Cancel::default();
        let now = (self.clock)();
        self.state.job = Some(running(kind.clone(), cancel.clone()));
        if self.inline_work {
            let (tx, rx) = std::sync::mpsc::channel();
            let report = jobs::run(&self.fs, &kind, step.as_ref(), cancel, now, &tx);
            let undo = jobs::undo_of(&kind, &report);
            drop(rx);
            let more = update::job_done(&mut self.state, kind, &report, undo);
            self.apply(more);
        } else {
            self.job = Some(jobs::spawn(self.fs.clone(), kind, step, cancel, now));
        }
    }

    /// Follows background work and the drive service; rebuilds when something changed. All of it
    /// waits for the person's hand, only the bar of a job goes on: what they press is what they
    /// saw.
    pub fn poll(&mut self) -> Result<(), UiError> {
        if self.is_busy() {
            self.poll_job();
            return Ok(());
        }
        let mut changed = self.poll_drives();
        changed |= self.poll_devices();
        changed |= self.poll_job();
        changed |= self.poll_foreign();
        changed |= self.poll_outer();
        changed |= self.poll_folder();
        changed |= self.poll_text();
        if let Some(rx) = self.thumbs.take() {
            let mut open = true;
            loop {
                match rx.try_recv() {
                    Ok(msg) => changed |= self.take_thumb(msg),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        open = false;
                        break;
                    }
                }
            }
            if open {
                self.thumbs = Some(rx);
            }
        }
        if changed {
            self.rebuild()?;
        }
        Ok(())
    }

    /// Whether a new page would take something out of the person's hand. The menu "Send to…" the
    /// desktop asked for is opened again with each: a device that comes joins it.
    fn is_busy(&self) -> bool {
        match self.state.outside.offer {
            crate::model::Offer::Open => self.ui.is_held(),
            _ => self.ui.is_busy(),
        }
    }

    fn poll_job(&mut self) -> bool {
        let Some(rx) = self.job.take() else {
            return false;
        };
        let busy = self.is_busy();
        loop {
            match rx.try_recv() {
                Ok(JobMsg::Progress(p)) => {
                    if let Some(job) = &mut self.state.job {
                        job.progress = p;
                    }
                    if let Some(bar) = self.built.progress {
                        let _ = self.ui.set_progress(bar, Some(p.fraction()));
                    }
                }
                Ok(end) if busy => {
                    // the end comes again when the page may change
                    let (tx, rx) = std::sync::mpsc::channel();
                    let _ = tx.send(end);
                    self.job = Some(rx);
                    return false;
                }
                Ok(JobMsg::Done(done)) => {
                    let (kind, report, undo) = *done;
                    let more = update::job_done(&mut self.state, kind, &report, undo);
                    self.apply(more);
                    return true;
                }
                Err(gone) if busy || gone == std::sync::mpsc::TryRecvError::Empty => {
                    self.job = Some(rx);
                    return false;
                }
                Err(_) => {
                    self.state.job = None;
                    self.state.dialog = Some(Dialog::Failed(FsError::Io, 1));
                    return true;
                }
            }
        }
    }

    /// Takes the paired devices a file can be sent to (`mesh.state`); `true` when they
    /// changed (the context menu offers them).
    fn poll_devices(&mut self) -> bool {
        let devices = self.ports.mesh.devices();
        if devices == self.state.outside.devices {
            return false;
        }
        self.state.outside.devices = devices;
        true
    }
}

impl App {
    /// "Places" or "More" of a phone's toolbar: opens its menu; a choice goes there or is done.
    pub(crate) fn menu_button(
        &mut self,
        node: ultar_ui::ui::NodeId,
        button: &Target,
        kind: &ActionKind,
    ) -> Result<Vec<Effect>, UiError> {
        let more = *button == Target::More;
        match kind {
            ActionKind::Activated => {
                let menu = match more {
                    true => crate::view::more_menu(&self.state),
                    false => self.places_menu(),
                };
                self.ui.open_menu(node, menu)?;
                Ok(Vec::new())
            }
            ActionKind::MenuChosen(id) if !more => Ok(self.place_chosen(*id)),
            kind => Ok(update::action(&mut self.state, button, kind, false)),
        }
    }

    pub(crate) fn places_menu(&self) -> Menu {
        let entries = place_entries(&self.state).into_iter().map(|(_, item)| item);
        Menu::new(entries.collect())
    }

    pub(crate) fn place_chosen(&mut self, id: u32) -> Vec<Effect> {
        let at = id.saturating_sub(PLACES_MENU) as usize;
        let target = place_entries(&self.state).into_iter().nth(at);
        target.map_or_else(Vec::new, |(target, _)| {
            update::action(&mut self.state, &target, &ActionKind::Activated, false)
        })
    }
}

/// Everywhere the phone's button "Places" leads, as the sidebar of a wide window does: the
/// person's places, the drives, the trash, the start page, "This device" (with every storage
/// and separated area), the shares and the paired devices. A menu holds [`MAX_MENU_ITEMS`]:
/// what does not fit is a drive (all are on "This device") or a device.
fn place_entries(s: &State) -> Vec<(Target, MenuItem)> {
    let mut out: Vec<(Target, Label)> = Vec::new();
    let own = s.outside.pick.is_none();
    let fixed = s.places.len() + usize::from(s.places.trash) + if own { 3 } else { 0 };
    let room = MAX_MENU_ITEMS.saturating_sub(fixed);
    let devices = if own { s.outside.devices.len() } else { 0 };
    let drives = s.drives.len().min(room - devices.min(room / 2));
    let areas = s.places.iter().enumerate();
    out.extend(areas.map(|(i, a)| (Target::Place(i), Label::key(a.label_key()))));
    let shown = s.drives.iter().enumerate().take(drives);
    out.extend(shown.map(|(i, d)| (Target::Drive(i), Label::data(&d.name))));
    if s.places.trash {
        out.push((Target::TrashPlace, Label::key("files.place.trash")));
    }
    if own {
        out.push((Target::StartPage, Label::key("files.start")));
        out.push((Target::DevicePage, Label::key("files.device")));
        out.push((Target::SharedPage, Label::key("files.shared")));
    }
    let shown = s.outside.devices.iter().enumerate();
    let peers = shown.take(devices.min(room - drives));
    out.extend(peers.map(|(i, d)| (Target::PeerPlace(i), Label::data(&d.name))));
    let entries = out.into_iter().zip(PLACES_MENU..);
    entries
        .map(|((target, label), id)| {
            let item = MenuItem::new(id, label);
            let away = |i: usize| s.outside.devices.get(i).is_some_and(|d| !d.reachable);
            let item = match &target {
                Target::TrashPlace | Target::StartPage => item.separated(),
                Target::PeerPlace(i) if away(*i) => item.disabled(),
                _ => item,
            };
            (target, item)
        })
        .collect()
}

/// A launcher service that cannot answer is shown as a failed dialog (not about this place).
fn port_failed(e: PortError) -> Dialog {
    let fs_error = match e {
        PortError::Unavailable => FsError::Io,
        PortError::NotInstalled | PortError::Refused => FsError::Permission,
    };
    Dialog::Failed(fs_error, 1)
}

/// How deep "Send to ▸ device" goes into a folder, and how many files it sends at most.
const SEND_DEPTH: usize = 16;
const SEND_MAX: usize = 1000;

/// The plain files at `loc`: `loc` itself when it is one, else the files in the folder and
/// its folders (links are never followed; at most [`SEND_MAX`]).
fn files_in(fs: &Fs, loc: &Loc, depth: usize, out: &mut Vec<Loc>) {
    let Ok(entry) = fs.stat(loc) else { return };
    match entry.kind {
        crate::fs::Kind::File if out.len() < SEND_MAX => out.push(loc.clone()),
        crate::fs::Kind::Folder if depth > 0 => {
            let mut entries = fs.list(loc).unwrap_or_default();
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            for e in entries {
                if let Ok(child) = loc.child(&e.name) {
                    files_in(fs, &child, depth - 1, out);
                }
            }
        }
        _ => {}
    }
}
