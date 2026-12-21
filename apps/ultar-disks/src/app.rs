//! The window: one card for the device's own storage and one for each drive, with the share
//! that is used; a removable drive can be ejected or – after a question with the new name, the
//! file system and the way of erasing (board DisksFormat) – erased and formatted, with the per
//! cent in a dialog while it runs (board DisksFormatProgress); an ejected drive that is still
//! put in is mounted again. Gold is not used: nothing here is the one main action, and the
//! erase is red.

use crate::port::Drives;
use ultar_bus::messages::volumes::{
    Ejected, FileSystem, Formatting, Mounted, Space as Usage, VolumesState, INTERNAL,
};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, EmptyState, Icon, InfoBar, Label, Progress, RadioGroup,
    RadioLayout, Scroll, Text, TextField, Tone,
};

/// What a button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Eject the drive with this id.
    Eject(String),
    /// Mount the ejected drive with this id again.
    Mount(String),
    /// Ask whether to format the drive with this id.
    Format(String),
    /// The question: the name of the new file system (`disks.format.name`).
    Name,
    /// The question: the file system, a radio group (`disks.format.fs`).
    FileSystem,
    /// The question: format only or erase completely, a radio group (`disks.format.erase`).
    Erase,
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
        mounted
            .or_else(ejected)
            .map_or_else(|| id.to_owned(), Clone::clone)
    }

    /// Takes the service's drive lists.
    fn take(&mut self, state: VolumesState) {
        self.drives = state.mounted;
        self.ejected = state.ejected;
        self.formatting = state.formatting;
        let running: Vec<String> = self.formatting.iter().map(|f| f.id.clone()).collect();
        self.background.retain(|id| running.contains(id));
    }

    /// Asks the service how things stand; `true` when something the window shows changed.
    fn ask(&mut self) -> bool {
        let before = (
            self.drives.clone(),
            self.ejected.clone(),
            self.spaces.clone(),
            self.asking.clone(),
            self.formatting.clone(),
        );
        if let Some(state) = self.port.changed() {
            self.take(state);
        }
        self.spaces = self.port.usage();
        // a question about a drive that is gone is gone too
        if self
            .asking
            .as_ref()
            .is_some_and(|a| !self.drives.iter().any(|d| d.id == a.id))
        {
            self.asking = None;
        }
        (
            self.drives.clone(),
            self.ejected.clone(),
            self.spaces.clone(),
            self.asking.clone(),
            self.formatting.clone(),
        ) != before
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
                    None => Some(("disks.notice.refused", name)),
                };
            }
            Target::Mount(id) => {
                let name = self.name_of(&id);
                self.notice = if self.port.mount(&id) {
                    // it comes back among the mounted drives with the service's next list
                    self.ejected.retain(|d| d.id != id);
                    Some(("disks.notice.mounted", name))
                } else {
                    Some(("disks.notice.mount_failed", name))
                };
            }
            // only a removable drive is ever asked about (the service refuses others too)
            Target::Format(id) => {
                let removable = self.drives.iter().any(|d| d.id == id && !d.internal);
                let name = self.name_of(&id);
                self.asking = removable.then_some(Ask {
                    id,
                    name,
                    fs: FileSystem::ExFat,
                    wipe: false,
                });
                self.notice = None;
            }
            Target::Cancel => self.asking = None,
            Target::Background => {
                if let Some(id) = self.progress().map(|f| f.id.clone()) {
                    self.background.push(id);
                }
            }
            Target::Name | Target::FileSystem | Target::Erase => {}
            Target::Go => {
                let Some(ask) = self.asking.clone() else {
                    return Ok(());
                };
                if ask.name_error().is_some() {
                    return Ok(());
                }
                self.asking = None;
                let (id, label) = (ask.id.clone(), ask.name.trim().to_owned());
                let name = self.name_of(&id);
                let started = self.port.format(&id, &label, ask.wipe, ask.fs);
                if started {
                    self.drives.retain(|d| d.id != id);
                    // the dialog with the per cent shows at once; the service's list follows
                    if !self.formatting.iter().any(|f| f.id == id) {
                        self.formatting.push(Formatting {
                            id: id.clone(),
                            label,
                            fs: ask.fs,
                            wipe: ask.wipe,
                            percent: 0,
                        });
                    }
                }
                let key = if started {
                    "disks.notice.formatting"
                } else {
                    "disks.notice.refused"
                };
                self.notice = Some((key, name));
            }
        }
        self.rebuild()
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

    /// A card with its head (the icon, the name and a muted note); returns the card.
    fn card_head(
        &mut self,
        icon: IconId,
        name: Label,
        note: Option<&str>,
    ) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let pad = Padding::symmetric(Space::S16, Space::S12);
        let card = self
            .ui
            .add(root, Flex::column().gap(Space::S8).padding(pad))?;
        let head = self
            .ui
            .add(card, Flex::row().gap(Space::S12).cross(CrossAlign::Center))?;
        self.ui.add(head, Icon::new(icon))?;
        self.ui.add_sized(head, Text::new(name), Sizing::grow(1))?;
        if let Some(key) = note {
            let note = Text::new(Label::key(key)).color(ColorRole::TextMuted);
            self.ui.add(head, note)?;
        }
        Ok(card)
    }

    /// The card of an ejected drive that is still put in: "Mount" where "Eject" was, nothing
    /// to measure.
    fn ejected_card(&mut self, drive: &Ejected) -> Result<(), UiError> {
        let icon = if drive.internal {
            IconId::Disk
        } else {
            IconId::Usb
        };
        let name = Label::data(&drive.name);
        let card = self.card_head(icon, name, Some("disks.ejected"))?;
        let row = self.ui.add(card, Flex::row().wrap().gap(Space::S8))?;
        let button = Button::new(Label::key("disks.mount")).variant(ButtonVariant::Plain);
        let node = self.ui.add(row, button)?;
        self.buttons.push((node, Target::Mount(drive.id.clone())));
        Ok(())
    }

    /// One card: the icon and name, how full, and the drive's buttons.
    fn card(
        &mut self,
        icon: IconId,
        name: Label,
        id: &str,
        drive: Option<Mounted>,
    ) -> Result<(), UiError> {
        let internal = drive.as_ref().is_some_and(|d| d.internal);
        let card = self.card_head(icon, name, internal.then_some("disks.read_only"))?;
        if let Some(drive) = drive.filter(|d| !d.internal) {
            // the drive's buttons in a row of their own: beside a long name they would not
            // fit a phone
            let row = self.ui.add(card, Flex::row().wrap().gap(Space::S8))?;
            for (key, target, variant) in [
                (
                    "disks.eject",
                    Target::Eject(drive.id.clone()),
                    ButtonVariant::Plain,
                ),
                (
                    "disks.format",
                    Target::Format(drive.id.clone()),
                    ButtonVariant::Quiet,
                ),
            ] {
                let node = self
                    .ui
                    .add(row, Button::new(Label::key(key)).variant(variant))?;
                self.buttons.push((node, target));
            }
        }
        if let Some(space) = self.space_of(id).filter(|s| s.total_bytes > 0).cloned() {
            let used = space.total_bytes.saturating_sub(space.free_bytes);
            let share = used as f32 / space.total_bytes as f32;
            self.ui
                .add(card, Progress::new(Label::key("disks.used")).value(share))?;
            let tr = self.ui.translator();
            let free = ultar_i18n::units::format_size(space.free_bytes, tr);
            let total = ultar_i18n::units::format_size(space.total_bytes, tr);
            let text = Label::key_with("disks.free", &[("free", &free), ("total", &total)]);
            self.ui
                .add(card, Text::new(text).color(ColorRole::TextMuted))?;
        }
        Ok(())
    }

    /// The question before formatting (board DisksFormat): the new name, the file system with
    /// what reads it, format only or erase completely, what is lost; "Cancel" first, the
    /// erase in red.
    fn question(&mut self, ask: &Ask) -> Result<(), UiError> {
        let name = self.name_of(&ask.id);
        // a phone: the choices as rows without their second line, the warning without the
        // note on flash drives – the whole question fits the screen
        let compact = self.ui.size().w < COMPACT;
        let root = self.ui.root();
        let title = Label::key_with("disks.confirm.title", &[("name", &name)]);
        let dialog = self.ui.add(root, Dialog::new(title).alert())?;
        if !compact {
            self.ui.add(
                dialog,
                Text::new(Label::key("disks.format.intro")).color(ColorRole::TextMuted),
            )?;
        }
        // the choices scroll between the title and the buttons when the window is low
        let high = (self.ui.size().h - CHROME).clamp(CHROME, BODY_MAX);
        let scroll = Scroll::new().flex(Flex::column().gap(Space::S12));
        let body = self
            .ui
            .add_sized(dialog, scroll, Sizing::AUTO.with_height(high))?;
        let field = TextField::new(Label::key("disks.format.name"))
            .text(&ask.name)
            .labelled();
        let field = self.ui.add(body, field)?;
        self.buttons.push((field, Target::Name));
        let max = ask.fs.max_label().to_string();
        let hint = Label::key_with(
            "disks.format.name_hint",
            &[("max", &max), ("fs", fs_name(ask.fs))],
        );
        self.ui
            .add(body, Text::new(hint).color(ColorRole::TextMuted))?;
        self.name_error(field, ask.name_error())?;
        let mut fs = RadioGroup::new(
            Label::key("disks.format.fs"),
            FILE_SYSTEMS
                .iter()
                .map(|f| Label::data(fs_name(*f)))
                .collect(),
        )
        .layout(if compact {
            RadioLayout::List
        } else {
            RadioLayout::Cards
        });
        if !compact {
            for (i, f) in FILE_SYSTEMS.iter().enumerate() {
                fs = fs.detail(i, Label::key(fs_what(*f)));
            }
        }
        let chosen = FILE_SYSTEMS.iter().position(|f| *f == ask.fs).unwrap_or(0);
        let fs = self.ui.add(body, fs.selected(chosen))?;
        self.buttons.push((fs, Target::FileSystem));
        let erase = RadioGroup::new(
            Label::key("disks.format.erase"),
            vec![
                Label::key("disks.confirm.quick"),
                Label::key("disks.confirm.full"),
            ],
        )
        .selected(usize::from(ask.wipe));
        let erase = if compact {
            erase.layout(RadioLayout::List)
        } else {
            erase
                .layout(RadioLayout::CardRow)
                .detail(0, Label::key("disks.format.quick_what"))
                .detail(1, Label::key("disks.format.full_what"))
        };
        let erase = self.ui.add(body, erase)?;
        self.buttons.push((erase, Target::Erase));
        let mut warn = InfoBar::new(
            Tone::Danger,
            Label::key_with("disks.format.lost", &[("name", &name)]),
        );
        if !compact {
            warn = warn.message(Label::key("disks.confirm.flash"));
        }
        self.ui.add(body, warn)?;
        let row = self.ui.add(
            dialog,
            Flex::row().wrap().gap(Space::S8).main(MainAlign::End),
        )?;
        let cancel = self.ui.add(
            row,
            Button::new(Label::key("disks.confirm.cancel")).variant(ButtonVariant::Plain),
        )?;
        self.buttons.push((cancel, Target::Cancel));
        let go = Button::new(Label::key("disks.format.go"))
            .variant(ButtonVariant::Danger)
            .icon(IconId::Trash);
        let go = self.ui.add(row, go)?;
        self.ui.set_disabled(go, ask.name_error().is_some())?;
        self.buttons.push((go, Target::Go));
        self.ui.set_cancel_action(dialog, Some(cancel))?;
        self.ui.open_dialog(dialog)?;
        Ok(())
    }

    /// The dialog of a running format (board DisksFormatProgress): the per cent, what is
    /// done, "In the background".
    fn running(&mut self, f: &Formatting) -> Result<(), UiError> {
        let name = self.name_of(&f.id);
        let root = self.ui.root();
        let title = Label::key_with("disks.progress.title", &[("name", &name)]);
        let dialog = self.ui.add(root, Dialog::new(title))?;
        self.ui.add(
            dialog,
            Text::new(Label::key("disks.progress.close")).color(ColorRole::TextMuted),
        )?;
        let percent = f.percent.to_string();
        let key = if f.wipe {
            "disks.progress.writing"
        } else {
            "disks.progress.making"
        };
        self.ui.add(
            dialog,
            Text::new(Label::key_with(key, &[("percent", &percent)])),
        )?;
        self.ui.add(
            dialog,
            Progress::new(Label::key("disks.progress.bar")).value(f32::from(f.percent) / 100.0),
        )?;
        let how = self
            .ui
            .translator()
            .t(if f.wipe {
                "disks.confirm.full"
            } else {
                "disks.confirm.quick"
            })
            .into_owned();
        let fs = fs_name(f.fs);
        let line = Label::key_with(
            "disks.progress.what",
            &[("how", &how), ("fs", fs), ("label", &f.label)],
        );
        self.ui
            .add(dialog, Text::new(line).color(ColorRole::TextMuted))?;
        let row = self
            .ui
            .add(dialog, Flex::row().gap(Space::S8).main(MainAlign::End))?;
        let back = self.ui.add(
            row,
            Button::new(Label::key("disks.progress.background")).variant(ButtonVariant::Plain),
        )?;
        self.buttons.push((back, Target::Background));
        self.ui.set_cancel_action(dialog, Some(back))?;
        self.ui.open_dialog(dialog)?;
        Ok(())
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
        if self.spaces.is_none() && self.drives.is_empty() && self.ejected.is_empty() {
            let empty = EmptyState::new(IconId::Disk, Label::key("disks.empty.title"))
                .message(Label::key("disks.empty.message"));
            let root = self.ui.root();
            self.ui.add_sized(root, empty, Sizing::grow(1))?;
            return Ok(());
        }
        self.card(IconId::Device, Label::key("disks.own"), INTERNAL, None)?;
        for drive in self.drives.clone() {
            let icon = if drive.internal {
                IconId::Disk
            } else {
                IconId::Usb
            };
            let (id, name) = (drive.id.clone(), Label::data(&drive.name));
            self.card(icon, name, &id, Some(drive))?;
        }
        for drive in self.ejected.clone() {
            self.ejected_card(&drive)?;
        }
        if let Some(ask) = self.asking.clone() {
            self.question(&ask)?;
        } else if let Some(f) = self.progress().cloned() {
            self.running(&f)?;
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
