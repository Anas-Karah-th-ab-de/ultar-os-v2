//! The window: one card for the device's own storage and one for each drive, with the share
//! that is used; a removable drive can be ejected or – after a question – erased and
//! formatted, an ejected drive that is still put in mounted again. Gold is not used: nothing
//! here is the one main action, and the erase is red.

use crate::port::Drives;
use ultar_bus::messages::volumes::{Ejected, Mounted, Space as Usage, VolumesState, INTERNAL};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, EmptyState, Icon, Label, Progress, Text};

/// What a button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Eject the drive with this id.
    Eject(String),
    /// Mount the ejected drive with this id again.
    Mount(String),
    /// Ask whether to format the drive with this id.
    Format(String),
    /// The question: no.
    Cancel,
    /// The question: format only.
    Quick,
    /// The question: erase completely, then format.
    Full,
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
    /// The drive the question is about.
    asking: Option<String>,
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
        self.asking.as_deref()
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
    }

    /// Asks the service how things stand; `true` when something the window shows changed.
    fn ask(&mut self) -> bool {
        let before = (
            self.drives.clone(),
            self.ejected.clone(),
            self.spaces.clone(),
            self.asking.clone(),
        );
        if let Some(state) = self.port.changed() {
            self.take(state);
        }
        self.spaces = self.port.usage();
        // a question about a drive that is gone is gone too
        if self
            .asking
            .as_ref()
            .is_some_and(|id| !self.drives.iter().any(|d| &d.id == id))
        {
            self.asking = None;
        }
        (
            self.drives.clone(),
            self.ejected.clone(),
            self.spaces.clone(),
            self.asking.clone(),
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
            if action.kind != ActionKind::Activated {
                continue;
            }
            let hit = self.buttons.iter().find(|(n, _)| *n == action.node);
            if let Some((_, target)) = hit.cloned() {
                self.press(target)?;
            }
        }
        Ok(())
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
                self.asking = removable.then_some(id);
                self.notice = None;
            }
            Target::Cancel => self.asking = None,
            Target::Quick | Target::Full => {
                let Some(id) = self.asking.take() else {
                    return Ok(());
                };
                let name = self.name_of(&id);
                let started = self.port.format(&id, &name, target == Target::Full);
                if started {
                    self.drives.retain(|d| d.id != id);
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

    /// The question before formatting: what is lost, the honest limit, three answers with
    /// "Cancel" first and the erase in red.
    fn question(&mut self, id: &str) -> Result<(), UiError> {
        let name = self.name_of(id);
        let root = self.ui.root();
        let pad = Padding::symmetric(Space::S16, Space::S12);
        let area = self
            .ui
            .add(root, Flex::column().gap(Space::S8).padding(pad))?;
        self.ui.add(
            area,
            Text::new(Label::key_with("disks.confirm.title", &[("name", &name)])),
        )?;
        for key in ["disks.confirm.message", "disks.confirm.flash"] {
            self.ui
                .add(area, Text::new(Label::key(key)).color(ColorRole::TextMuted))?;
        }
        // the answers wrap on a phone (three buttons do not fit one line in every language)
        let row = self.ui.add(area, Flex::row().wrap().gap(Space::S8))?;
        for (key, target, variant) in [
            ("disks.confirm.cancel", Target::Cancel, ButtonVariant::Plain),
            ("disks.confirm.quick", Target::Quick, ButtonVariant::Plain),
            ("disks.confirm.full", Target::Full, ButtonVariant::Danger),
        ] {
            let node = self
                .ui
                .add(row, Button::new(Label::key(key)).variant(variant))?;
            self.buttons.push((node, target));
        }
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
        // the question comes first: below several drives it fell under the window's edge on
        // a phone (OFFEN-PLAN 11.6)
        if let Some(id) = self.asking.clone() {
            self.question(&id)?;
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
