//! The window: one card for the device's own storage and one for each drive, with the share
//! that is used; a removable drive can be ejected or – after a question with the new name, the
//! file system and the way of erasing (board DisksFormat) – erased and formatted, with the per
//! cent in a dialog while it runs (board DisksFormatProgress); an ejected drive that is still
//! put in is mounted again; an encrypted one is opened with its password, which the system
//! dialog asks for (board DisksLocked). Gold is not used: nothing here is the one main action,
//! and the erase is red.

use crate::port::Drives;

mod cards;
mod question;
use ultar_bus::messages::volumes::{
    DriveKind, Ejected, FileSystem, Format, Formatting, MountOutcome, Mounted, Space as Usage,
    VolumesState, INTERNAL,
};
use ultar_bus::messages::volumes_crypt::{Encrypted, UnlockOutcome};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, EmptyState, Icon, InfoBar, Label, Progress,
    RadioGroup, RadioLayout, Scroll, Text, TextField, Tone,
};

/// What a button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Eject the drive with this id.
    Eject(String),
    /// Mount the ejected drive with this id again.
    Mount(String),
    /// Open the encrypted drive with this id (`disks.unlock`).
    Unlock(String),
    /// Ask whether to format the drive with this id.
    Format(String),
    /// The question: the name of the new file system (`disks.format.name`).
    Name,
    /// The question: the file system, a radio group (`disks.format.fs`).
    FileSystem,
    /// The question: format only or erase completely, a radio group (`disks.format.erase`).
    Erase,
    /// The question: with a password, a check row (`disks.format.encrypt`).
    Encrypt,
    /// The question: no (`disks.format.cancel`).
    Cancel,
    /// The question: format now (`disks.format.go`).
    Go,
    /// The running format goes on without its dialog (`disks.format.cancel` of
    /// DisksFormatProgress: "In the background").
    Background,
}

/// Below this width the question is laid out for a phone.
const COMPACT: f32 = 600.0;
/// What the question needs besides its scrolling part: title, buttons, margins.
const CHROME: f32 = 220.0;
/// The scrolling part of the question at most (its content on a wide window).
const BODY_MAX: f32 = 600.0;

/// The file systems in the order of the question (board DisksFormat).
pub const FILE_SYSTEMS: [FileSystem; 3] = [FileSystem::ExFat, FileSystem::Fat32, FileSystem::Ext4];

/// What the question about formatting holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The drive.
    pub id: String,
    /// The new name as typed.
    pub name: String,
    /// The new file system.
    pub fs: FileSystem,
    /// Erase completely first.
    pub wipe: bool,
    /// The new drive gets a password.
    pub encrypt: bool,
    /// It is encrypted now: its keys are destroyed.
    pub locked: bool,
}

impl Ask {
    /// Why the name does not fit the file system (`None`: it fits).
    pub fn name_error(&self) -> Option<&'static str> {
        let name = self.name.trim();
        let too_long = match self.fs {
            FileSystem::Ext4 => name.len() > self.fs.max_label(),
            FileSystem::ExFat => name.encode_utf16().count() > self.fs.max_label(),
            FileSystem::Fat32 => name.chars().count() > self.fs.max_label(),
        };
        if too_long {
            return Some("disks.format.name_long");
        }
        let fat_letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_');
        (self.fs == FileSystem::Fat32 && !name.chars().all(fat_letters))
            .then_some("disks.format.name_fat")
    }
}

fn fs_what(fs: FileSystem) -> &'static str {
    match fs {
        FileSystem::ExFat => "disks.fs.exfat.what",
        FileSystem::Fat32 => "disks.fs.fat32.what",
        FileSystem::Ext4 => "disks.fs.ext4.what",
    }
}

/// The file system's own name (the same in every language).
pub fn fs_name(fs: FileSystem) -> &'static str {
    match fs {
        FileSystem::ExFat => "exFAT",
        FileSystem::Fat32 => "FAT32",
        FileSystem::Ext4 => "ext4",
    }
}

/// A line under the cards saying what happened: the message key and the drive's name.
pub type Notice = (&'static str, String);

/// The drives window.
pub struct DisksApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    port: Box<dyn Drives>,
    drives: Vec<Mounted>,
    ejected: Vec<Ejected>,
    encrypted: Vec<Encrypted>,
    spaces: Option<Vec<Usage>>,
    /// The question about formatting a drive.
    asking: Option<Ask>,
    /// Drives being formatted (from the service) and those whose dialog was sent to the
    /// background.
    formatting: Vec<Formatting>,
    background: Vec<String>,
    notice: Option<Notice>,
    buttons: Vec<(NodeId, Target)>,
}

impl DisksApp {
    /// A window on the drive service `port`.
    pub fn new(ui: Ui, port: Box<dyn Drives>) -> Result<DisksApp, UiError> {
        let mut app = DisksApp {
            ui,
            port,
            drives: Vec::new(),
            ejected: Vec::new(),
            encrypted: Vec::new(),
            spaces: None,
            asking: None,
            formatting: Vec::new(),
            background: Vec::new(),
            notice: None,
            buttons: Vec::new(),
        };
        app.ask();
        app.rebuild()?;
        Ok(app)
    }

    /// The drives shown.
    pub fn drives(&self) -> &[Mounted] {
        &self.drives
    }

    /// The ejected drives shown (still put in, with "Mount").
    pub fn ejected(&self) -> &[Ejected] {
        &self.ejected
    }

    /// The drive a question is open about.
    pub fn asking(&self) -> Option<&str> {
        self.asking.as_ref().map(|a| a.id.as_str())
    }

    /// The question about formatting, as it stands.
    pub fn ask_state(&self) -> Option<&Ask> {
        self.asking.as_ref()
    }

    /// The drive whose progress dialog is shown, with how far it is.
    pub fn progress(&self) -> Option<&Formatting> {
        self.formatting
            .iter()
            .find(|f| !self.background.contains(&f.id))
    }

    /// What the line under the cards says.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// The node of the button for `target`.
    pub fn button(&self, target: &Target) -> Option<NodeId> {
        self.buttons
            .iter()
            .find(|(_, t)| t == target)
            .map(|(n, _)| *n)
    }

    fn name_of(&self, id: &str) -> String {
        let mounted = self.drives.iter().find(|d| d.id == id).map(|d| &d.name);
        let ejected = || self.ejected.iter().find(|d| d.id == id).map(|d| &d.name);
        if let Some(name) = mounted.or_else(ejected) {
            return name.clone();
        }
        let closed = self.encrypted.iter().find(|e| e.id == id);
        closed.map_or_else(|| id.to_owned(), |e| self.closed_name(e))
    }

    /// An encrypted drive that is closed has no name to read: what it is and how big.
    fn closed_name(&self, e: &Encrypted) -> String {
        let key = match e.kind {
            DriveKind::Usb => "disks.closed.usb",
            DriveKind::Card => "disks.closed.card",
            DriveKind::Disk => "disks.closed.disk",
        };
        let tr = self.ui.translator();
        let size = ultar_i18n::units::format_size(e.size_bytes, tr);
        let name = Label::key_with(key, &[("size", &size)]);
        name.resolve(tr).into_owned()
    }

    /// The encrypted drives that are put in and closed.
    pub fn closed(&self) -> impl Iterator<Item = &Encrypted> {
        let ejected = |e: &&Encrypted| !self.ejected.iter().any(|d| d.id == e.id);
        self.encrypted.iter().filter(|e| !e.open).filter(ejected)
    }

    /// Takes the service's drive lists.
    fn take(&mut self, state: VolumesState) {
        self.drives = state.mounted;
        self.ejected = state.ejected;
        self.encrypted = state.encrypted;
        self.formatting = state.formatting;
        let running: Vec<String> = self.formatting.iter().map(|f| f.id.clone()).collect();
        self.background.retain(|id| running.contains(id));
    }

    /// Asks the service how things stand; `true` when something the window shows changed.
    fn ask(&mut self) -> bool {
        let before = self.shown();
        if let Some(state) = self.port.changed() {
            self.take(state);
        }
        self.spaces = self.port.usage();
        // a question about a drive that is gone is gone too
        if self.asking.as_ref().is_some_and(|a| !self.formats(&a.id)) {
            self.asking = None;
        }
        self.shown() != before
    }

    /// Everything of the service the window shows.
    fn shown(&self) -> (VolumesState, Option<Vec<Usage>>, Option<Ask>) {
        let state = VolumesState {
            mounted: self.drives.clone(),
            ejected: self.ejected.clone(),
            formatting: self.formatting.clone(),
            encrypted: self.encrypted.clone(),
        };
        (state, self.spaces.clone(), self.asking.clone())
    }

    /// Whether the drive `id` can be formatted here: one that can be pulled, mounted or closed.
    fn formats(&self, id: &str) -> bool {
        let mounted = self.drives.iter().any(|d| d.id == id && !d.internal);
        mounted || self.closed().any(|e| e.id == id && !e.internal)
    }

    /// Asks the service how things stand and builds the window anew when that changed
    /// anything (the binary does this every few seconds: the focus must not get lost).
    pub fn refresh(&mut self) -> Result<(), UiError> {
        if self.ask() {
            self.rebuild()?;
        }
        Ok(())
    }

    /// Takes a new drive list when the service sent one; `true`: the window changed.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        match self.port.changed() {
            Some(state) => {
                self.take(state);
                self.ask();
                self.rebuild().map(|()| true)
            }
            None => Ok(false),
        }
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            let hit = self.buttons.iter().find(|(n, _)| *n == action.node);
            let Some((node, target)) = hit.cloned() else {
                continue;
            };
            match (target, action.kind) {
                (Target::Name, ActionKind::TextChanged) => self.named(node)?,
                (Target::Name, ActionKind::Submitted) => self.press(Target::Go)?,
                (Target::FileSystem, ActionKind::Selected(i)) => {
                    if let (Some(a), Some(fs)) = (self.asking.as_mut(), FILE_SYSTEMS.get(i)) {
                        a.fs = *fs;
                    }
                    self.rebuild()?;
                }
                (Target::Erase, ActionKind::Selected(i)) => {
                    if let Some(a) = self.asking.as_mut() {
                        a.wipe = i == 1;
                    }
                    self.rebuild()?;
                }
                (Target::Encrypt, ActionKind::Toggled(on)) => {
                    if let Some(a) = self.asking.as_mut() {
                        a.encrypt = on;
                    }
                }
                (target, ActionKind::Activated) => self.press(target)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// The name was typed: kept, and what does not fit is said under the field (no rebuild:
    /// the caret stays).
    fn named(&mut self, field: NodeId) -> Result<(), UiError> {
        let text = self.ui.text(field)?.to_owned();
        let Some(a) = self.asking.as_mut() else {
            return Ok(());
        };
        a.name = text;
        let error = a.name_error();
        self.name_error(field, error)
    }

    fn name_error(&mut self, field: NodeId, error: Option<&'static str>) -> Result<(), UiError> {
        let fs = self.asking.as_ref().map_or(FileSystem::Fat32, |a| a.fs);
        let max = fs.max_label().to_string();
        let label = error.map(|k| Label::key_with(k, &[("max", &max)]));
        self.ui.set_error(field, label)
    }

    fn press(&mut self, target: Target) -> Result<(), UiError> {
        match target {
            Target::Eject(id) => {
                let name = self.name_of(&id);
                self.notice = match self.port.eject(&id) {
                    Some(true) => {
                        self.ejected_here(&id);
                        Some(("disks.notice.ejected", name))
                    }
                    Some(false) => Some(("disks.notice.busy", name)),
                    None => Some(("disks.notice.eject_refused", name)),
                };
            }
            Target::Mount(id) => {
                let name = self.name_of(&id);
                self.notice = match self.port.mount(&id) {
                    MountOutcome::Done => {
                        // it comes back among the mounted drives with the service's next list
                        self.ejected.retain(|d| d.id != id);
                        Some(("disks.notice.mounted", name))
                    }
                    // encrypted: the system dialog asks for its password now
                    MountOutcome::Asked => None,
                    _ => Some(("disks.notice.mount_failed", name)),
                };
            }
            Target::Unlock(id) => {
                let name = self.name_of(&id);
                self.notice = match self.port.unlock(&id) {
                    UnlockOutcome::Asked => None,
                    UnlockOutcome::Busy => Some(("disks.notice.unlock_busy", name)),
                    UnlockOutcome::Unknown => Some(("disks.notice.mount_failed", name)),
                };
            }
            Target::Format(id) => self.ask_format(id),
            Target::Cancel => self.asking = None,
            Target::Background => {
                if let Some(id) = self.progress().map(|f| f.id.clone()) {
                    self.background.push(id);
                }
            }
            Target::Name | Target::FileSystem | Target::Erase | Target::Encrypt => {}
            Target::Go => self.go(),
        }
        self.rebuild()
    }

    /// "Format…": only a removable drive is ever asked about (the service refuses others too).
    /// One that has a password now is offered one again.
    fn ask_format(&mut self, id: String) {
        let closed = self.closed().any(|e| e.id == id);
        let locked = self.encrypted.iter().any(|e| e.id == id);
        let name = match closed {
            true => String::new(),
            false => self.name_of(&id),
        };
        self.asking = self.formats(&id).then_some(Ask {
            id,
            name,
            fs: FileSystem::ExFat,
            wipe: false,
            encrypt: locked,
            locked,
        });
        self.notice = None;
    }

    /// The drive `id` was ejected: its card stays, with "Mount" where "Eject" was, until the
    /// service's next list says the same (or that it was pulled out).
    fn ejected_here(&mut self, id: &str) {
        let Some(at) = self.drives.iter().position(|d| d.id == id) else {
            return;
        };
        let d = self.drives.remove(at);
        if !self.ejected.iter().any(|e| e.id == id) {
            self.ejected.push(Ejected {
                id: d.id,
                name: d.name,
                internal: d.internal,
                kind: d.kind,
            });
        }
    }

    fn space_of(&self, id: &str) -> Option<&Usage> {
        self.spaces.as_ref()?.iter().find(|s| s.id == id)
    }

    /// Builds the tree (also after a size change); the focus stays on the button it was on.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let focus = self.ui.focused().and_then(|node| {
            let hit = self.buttons.iter().find(|(n, _)| *n == node);
            hit.map(|(_, target)| target.clone())
        });
        self.build()?;
        // after "Eject" the focus goes to "Mount" of the same drive, and back
        let swapped = |target: &Target| match target {
            Target::Eject(id) => Some(Target::Mount(id.clone())),
            Target::Mount(id) => Some(Target::Eject(id.clone())),
            _ => None,
        };
        let node = focus.and_then(|target| {
            let same = self.button(&target);
            same.or_else(|| swapped(&target).and_then(|t| self.button(&t)))
        });
        if let Some(node) = node {
            self.ui.focus(node)?;
        }
        Ok(())
    }

    fn build(&mut self) -> Result<(), UiError> {
        self.buttons.clear();
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let nothing = self.drives.is_empty() && self.ejected.is_empty();
        if self.spaces.is_none() && nothing && self.encrypted.is_empty() {
            let empty = EmptyState::new(IconId::Disk, Label::key("disks.empty.title"))
                .message(Label::key("disks.empty.message"));
            let root = self.ui.root();
            self.ui.add_sized(root, empty, Sizing::grow(1))?;
            return Ok(());
        }
        // the question comes first: below several drives it fell under the window's edge on
        // a phone (OFFEN-PLAN 11.6)
        if let Some(id) = self.asking.clone() {
            self.question(&id)?;
        } else if let Some(f) = self.progress().cloned() {
            self.running(&f)?;
        }
        self.own_card()?;
        for drive in self.drives.clone() {
            self.card(&drive)?;
        }
        let closed: Vec<Encrypted> = self.closed().cloned().collect();
        for drive in &closed {
            self.closed_card(drive)?;
        }
        for drive in self.ejected.clone() {
            self.ejected_card(&drive)?;
        }
        if let Some((key, name)) = self.notice.clone() {
            let root = self.ui.root();
            let pad = Padding::symmetric(Space::S16, Space::S8);
            let line = self.ui.add(root, Flex::row().padding(pad))?;
            self.ui
                .add(line, Text::new(Label::key_with(key, &[("name", &name)])))?;
        }
        Ok(())
    }
}
