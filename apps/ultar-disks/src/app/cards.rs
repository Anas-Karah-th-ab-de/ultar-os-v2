//! The cards of the list: the device's own storage, a drive, an encrypted drive that is closed
//! (board DisksLocked), an ejected drive that is still put in.

use super::*;
use ultar_ui::ui::Rows;

/// The icon of a drive.
fn icon(kind: DriveKind) -> IconId {
    if kind.removable() {
        IconId::Usb
    } else {
        IconId::Disk
    }
}

/// The list of cards.
#[derive(Default)]
pub(super) struct Cards {
    /// The scrolling list of the page shown (none in the empty window).
    pub(super) list: Option<NodeId>,
    /// The drives, top to bottom. A card keeps its place as long as its drive is put in – mounted,
    /// closed or ejected –, and a new one comes below: after "Eject" the "Eject" of the next
    /// drive must not come under the pointer.
    pub(super) rows: Rows,
}

impl DisksApp {
    /// The rows of the cards.
    pub fn rows(&mut self) -> &mut Rows {
        &mut self.cards.rows
    }

    /// The page of the drives: the device's own storage, then a card for each drive.
    pub(super) fn drives_page(&mut self) -> Result<(), UiError> {
        self.own_card()?;
        let closed: Vec<Encrypted> = self.closed().cloned().collect();
        let mounted = self.drives.iter().map(|d| &d.id);
        let ids = mounted.chain(closed.iter().map(|d| &d.id));
        let ids = ids.chain(self.ejected.iter().map(|d| &d.id));
        let ids = ids.cloned().collect();
        for id in self.cards.rows.arrange(ids, Instant::now()) {
            if let Some(drive) = self.drives.iter().find(|d| d.id == id).cloned() {
                self.card(&drive)?;
            } else if let Some(drive) = closed.iter().find(|d| d.id == id) {
                self.closed_card(drive)?;
            } else if let Some(drive) = self.ejected.iter().find(|d| d.id == id).cloned() {
                self.ejected_card(&drive)?;
            }
        }
        Ok(())
    }

    /// A card with its head (the icon, the name and a muted note) in the list; returns the card.
    fn card_head(
        &mut self,
        icon: IconId,
        name: Label,
        note: Option<&str>,
    ) -> Result<NodeId, UiError> {
        let list = self.cards.list.unwrap_or_else(|| self.ui.root());
        let pad = Padding::symmetric(Space::S16, Space::S12);
        let card = self
            .ui
            .add(list, Flex::column().gap(Space::S8).padding(pad))?;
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

    /// The buttons of a card, in a row of their own: beside a long name they would not fit a
    /// phone.
    fn card_buttons(
        &mut self,
        card: NodeId,
        buttons: Vec<(&str, Target, ButtonVariant)>,
    ) -> Result<(), UiError> {
        let row = self.ui.add(card, Flex::row().wrap().gap(Space::S8))?;
        for (key, target, variant) in buttons {
            let button = Button::new(Label::key(key)).variant(variant);
            let node = self.ui.add(row, button)?;
            self.buttons.push((node, target));
        }
        Ok(())
    }

    /// The card of an ejected drive that is still put in: "Mount" where "Eject" was, nothing
    /// to measure.
    fn ejected_card(&mut self, drive: &Ejected) -> Result<(), UiError> {
        let name = Label::data(&self.name_of(&drive.id));
        let card = self.card_head(icon(drive.kind), name, Some("disks.ejected"))?;
        let mount = Target::Mount(drive.id.clone());
        self.card_buttons(card, vec![("disks.mount", mount, ButtonVariant::Plain)])
    }

    /// The card of an encrypted drive that is closed (board DisksLocked): what it is and how
    /// big, "Unlock…", and for one that can be pulled "Format…".
    fn closed_card(&mut self, drive: &Encrypted) -> Result<(), UiError> {
        let name = Label::data(&self.name_of(&drive.id));
        let card = self.card_head(IconId::Lock, name, Some("disks.encrypted"))?;
        let unlock = Target::Unlock(drive.id.clone());
        let mut buttons = vec![("disks.unlock", unlock, ButtonVariant::Plain)];
        if !drive.internal {
            let format = Target::Format(drive.id.clone());
            buttons.push(("disks.format", format, ButtonVariant::Quiet));
        }
        self.card_buttons(card, buttons)
    }

    /// The card of the device's own storage: how full it is.
    fn own_card(&mut self) -> Result<(), UiError> {
        let card = self.card_head(IconId::Device, Label::key("disks.own"), None)?;
        self.space(card, INTERNAL)
    }

    /// The card of a mounted drive: the icon and name, its buttons, and how full.
    fn card(&mut self, drive: &Mounted) -> Result<(), UiError> {
        let encrypted = self.encrypted.iter().any(|e| e.id == drive.id);
        let note = match (drive.read_only, encrypted) {
            (true, true) => Some("disks.encrypted_read_only"),
            (true, false) => Some("disks.read_only"),
            (false, true) => Some("disks.encrypted"),
            (false, false) => None,
        };
        let name = Label::data(&self.name_of(&drive.id));
        let card = self.card_head(icon(drive.kind), name, note)?;
        if !drive.internal {
            let eject = Target::Eject(drive.id.clone());
            let format = Target::Format(drive.id.clone());
            let buttons = vec![
                ("disks.eject", eject, ButtonVariant::Plain),
                ("disks.format", format, ButtonVariant::Quiet),
            ];
            self.card_buttons(card, buttons)?;
        }
        self.space(card, &drive.id)
    }

    /// How full the drive `id` is: the bar and "x free of y".
    fn space(&mut self, card: NodeId, id: &str) -> Result<(), UiError> {
        let Some(space) = self.space_of(id).filter(|s| s.total_bytes > 0).cloned() else {
            return Ok(());
        };
        let used = space.total_bytes.saturating_sub(space.free_bytes);
        let share = used as f32 / space.total_bytes as f32;
        let bar = Progress::new(Label::key("disks.used")).value(share);
        self.ui.add(card, bar)?;
        let tr = self.ui.translator();
        let free = ultar_i18n::units::format_size(space.free_bytes, tr);
        let total = ultar_i18n::units::format_size(space.total_bytes, tr);
        let text = Label::key_with("disks.free", &[("free", &free), ("total", &total)]);
        let text = Text::new(text).color(ColorRole::TextMuted);
        self.ui.add(card, text)?;
        Ok(())
    }
}
