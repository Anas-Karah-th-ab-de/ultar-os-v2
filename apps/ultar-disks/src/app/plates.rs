//! The page "Disks" (boards DisksPartitions, DisksHealth; OFFEN-PLAN 9.9c, 9.13): each disk as a
//! whole – what it says about its state, its partitions and the room between them, and what can be
//! done with each. The one the system lies on is shown and never offered for a change.

use super::*;
use crate::change::{offers, What};
use ultar_bus::messages::volumes_disks::{
    Condition, Content, Disk, DiskWork, Health, PartRole, Reason, Slice, TableKind, WorkState,
};
use ultar_i18n::units::{drive_name, format_size};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Weight};
use ultar_ui::tokens::typography;
use ultar_ui::widgets::{Badge, BarEdge, Card, IconButton, Menu, MenuItem};

/// What the page holds.
#[derive(Default)]
pub(super) struct Plates {
    /// The page is shown (else the drives).
    pub(super) open: bool,
    /// The disks as the service answered last.
    pub(super) list: Option<Vec<Disk>>,
    /// It was asked for and has not answered yet.
    pub(super) waiting: bool,
    /// The change that goes on, or the last one.
    pub(super) work: Option<DiskWork>,
    /// A change was asked for in this window: its end is shown.
    pub(super) mine: bool,
    /// The question about a disk.
    pub(super) asking: Option<Question>,
}

fn role_key(role: PartRole) -> Option<&'static str> {
    match role {
        PartRole::Files => None,
        PartRole::Boot => Some("disks.part.boot"),
        PartRole::Ultar => Some("disks.part.ultar"),
        PartRole::Windows => Some("disks.part.windows"),
        PartRole::Swap => Some("disks.part.swap"),
        PartRole::Pool => Some("disks.part.pool"),
        PartRole::Free => Some("disks.part.free"),
    }
}

/// What lies in a partition: the file system's own name, else a text.
fn content(slice: &Slice) -> Label {
    match slice.content {
        Content::Fat => Label::data("FAT"),
        Content::ExFat => Label::data("exFAT"),
        Content::Ext4 => Label::data("ext4"),
        Content::Ntfs => Label::data("NTFS"),
        Content::Luks => Label::key("disks.encrypted"),
        Content::BitLocker => Label::key("disks.part.bitlocker"),
        Content::Unknown => Label::key("disks.part.unknown"),
    }
}

fn condition(health: &Health) -> (Tone, &'static str) {
    match health.condition {
        Condition::Unknown => (Tone::Neutral, "disks.health.unknown"),
        Condition::Good => (Tone::Success, "disks.health.good"),
        Condition::Watch => (Tone::Warning, "disks.health.watch"),
        Condition::Failing => (Tone::Danger, "disks.health.failing"),
    }
}

fn reason_key(reason: Reason) -> &'static str {
    match reason {
        Reason::OwnVerdict => "disks.reason.own",
        Reason::ReadOnly => "disks.reason.read_only",
        Reason::Spare => "disks.reason.spare",
        Reason::Worn => "disks.reason.worn",
        Reason::BadSectors => "disks.reason.bad_sectors",
        Reason::Hot => "disks.reason.hot",
    }
}

/// The text key of what can be done with a partition.
fn offer_key(what: &What) -> &'static str {
    match what {
        What::Rename { .. } => "disks.part.rename",
        What::Grow { .. } => "disks.part.grow",
        _ => "disks.part.delete",
    }
}

fn heading(name: Label) -> Text {
    Text::new(name).spec(TextSpec::new(typography::BODY).weight(Weight::Semibold))
}

fn muted(label: Label) -> Text {
    Text::new(label).color(ColorRole::TextMuted)
}

impl DisksApp {
    /// The disk `id` as the service listed it.
    pub(super) fn plate(&self, id: &str) -> Option<&Disk> {
        self.plates.list.iter().flatten().find(|d| d.id == id)
    }

    /// The name of a disk: as its maker calls it, else what it is and how big.
    pub(super) fn plate_name(&self, disk: &Disk) -> String {
        let bytes = disk.size_bytes;
        drive_name(disk.kind.word(), &disk.model, bytes, self.ui.translator())
    }

    /// The name of a partition: its own, else its file system's, else its number on the disk.
    pub(super) fn part_name(&self, disk: &Disk, start: u64) -> String {
        let mut parts = disk.slices.iter().filter(|s| s.role != PartRole::Free);
        let number = parts.clone().position(|s| s.start == start);
        let slice = parts.find(|s| s.start == start);
        let named = slice.map(|s| match s.name.trim() {
            "" => plain_name(s.label.trim()).into_owned(),
            name => plain_name(name).into_owned(),
        });
        named.filter(|n| !n.is_empty()).unwrap_or_else(|| {
            let number = (number.unwrap_or_default() + 1).to_string();
            let args = [("number", ultar_i18n::Arg::Str(&number))];
            self.ui.translator().t_args("disks.part.unnamed", &args)
        })
    }

    /// The page: one card for each disk.
    pub(super) fn plates_page(&mut self, list: NodeId) -> Result<(), UiError> {
        let Some(disks) = self.plates.list.clone() else {
            let (title, text) = match self.plates.waiting {
                true => ("disks.disks.waiting", "disks.disks.waiting_what"),
                false => ("disks.empty.title", "disks.empty.message"),
            };
            let empty = EmptyState::new(IconId::Disk, Label::key(title));
            self.ui.add(list, empty.message(Label::key(text)))?;
            return Ok(());
        };
        for disk in &disks {
            self.plate_card(list, disk)?;
        }
        Ok(())
    }

    fn plate_card(&mut self, list: NodeId, disk: &Disk) -> Result<(), UiError> {
        let card = self.ui.add(list, Card::padded())?;
        let row = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
        let head = self.ui.add(card, row)?;
        let icon = if disk.kind.removable() {
            IconId::Usb
        } else {
            IconId::Disk
        };
        self.ui.add(head, Icon::new(icon))?;
        let name = Label::data(&self.plate_name(disk));
        self.ui.add_sized(head, heading(name), Sizing::grow(1))?;
        // (a disk its maker gave no name has its size in the name)
        if !disk.model.trim().is_empty() {
            let size = format_size(disk.size_bytes, self.ui.translator());
            self.ui.add(head, muted(Label::data(&size)))?;
        }
        self.health(card, disk)?;
        self.work_line(card, disk)?;
        self.table_line(card, disk)?;
        for slice in &disk.slices {
            self.slice_row(card, disk, slice)?;
        }
        if disk.system || self.changing() {
            return Ok(());
        }
        let row = Flex::row().wrap().gap(Space::S8);
        let row = self.ui.add(card, row)?;
        let table = Button::new(Label::key("disks.disk.table")).variant(ButtonVariant::Plain);
        let node = self.ui.add(row, table)?;
        self.buttons.push((node, Target::Table(disk.id.clone())));
        let erase = Button::new(Label::key("disks.disk.erase")).variant(ButtonVariant::Quiet);
        let node = self.ui.add(row, erase)?;
        self.buttons.push((node, Target::Wipe(disk.id.clone())));
        Ok(())
    }

    /// The state a disk says it is in, what is wrong, and the facts behind it.
    fn health(&mut self, card: NodeId, disk: &Disk) -> Result<(), UiError> {
        let health = &disk.health;
        let (tone, key) = condition(health);
        if matches!(health.condition, Condition::Watch | Condition::Failing) {
            let save = Label::key("disks.health.save");
            let bar = InfoBar::new(tone, Label::key(key)).message(save);
            self.ui.add(card, bar)?;
            for reason in &health.reasons {
                let line = Text::new(Label::key(reason_key(*reason)));
                self.ui.add(card, line)?;
            }
        }
        let tr = self.ui.translator();
        let whole = |n: u64| ultar_i18n::numbers::format_uint(n, tr.lang());
        let celsius = health.celsius.map(|c| c.to_string());
        let worn = health.worn_percent.map(|w| w.to_string());
        let written = health.written_bytes.map(|b| format_size(b, tr));
        let facts = [
            ("disks.health.celsius", celsius),
            ("disks.health.worn", worn),
            ("disks.health.hours", health.hours.map(whole)),
            ("disks.health.written", written),
            (
                "disks.health.bad",
                health.bad_sectors.filter(|n| *n > 0).map(whole),
            ),
        ];
        let row = Flex::row().wrap().gap(Space::S12);
        let row = self.ui.add(card, row.cross(CrossAlign::Center))?;
        if disk.system {
            let badge = Badge::new(Label::key("disks.disk.system"));
            self.ui.add(row, badge.with(IconId::Lock))?;
        }
        if matches!(health.condition, Condition::Unknown | Condition::Good) {
            let mut badge = Badge::new(Label::key(key)).tone(tone);
            if health.condition == Condition::Good {
                badge = badge.with_icon();
            }
            self.ui.add(row, badge)?;
        }
        for (key, value) in facts {
            if let Some(value) = value {
                let fact = Label::key_with(key, &[("value", &value)]);
                self.ui.add(row, muted(fact))?;
            }
        }
        Ok(())
    }

    /// How far the change of this disk is, or how the one asked for here ended.
    fn work_line(&mut self, card: NodeId, disk: &Disk) -> Result<(), UiError> {
        let work = self.plates.work.as_ref().filter(|w| w.disk == disk.id);
        let Some(state) = work.map(|w| w.state) else {
            return Ok(());
        };
        let (tone, key) = match state {
            WorkState::Running(percent) => {
                let value = percent.to_string();
                let line = Label::key_with("disks.work.running", &[("percent", &value)]);
                self.ui.add(card, Text::new(line))?;
                let bar = Progress::new(Label::key("disks.work.bar"));
                let bar = bar.value(f32::from(percent) / 100.0);
                self.ui.add(card, bar)?;
                return Ok(());
            }
            WorkState::Asking => (Tone::Info, "disks.work.asking"),
            _ if !self.plates.mine => return Ok(()),
            WorkState::Done => (Tone::Success, "disks.work.done"),
            WorkState::Refused => (Tone::Neutral, "disks.work.refused"),
            WorkState::InUse => (Tone::Warning, "disks.work.in_use"),
            WorkState::Failed => (Tone::Danger, "disks.work.failed"),
        };
        self.ui.add(card, InfoBar::new(tone, Label::key(key)))?;
        Ok(())
    }

    /// What there is to say about the table itself: none, an old one, a broken one.
    fn table_line(&mut self, card: NodeId, disk: &Disk) -> Result<(), UiError> {
        let key = match disk.table {
            TableKind::Gpt => return Ok(()),
            TableKind::None if disk.slices.is_empty() => "disks.table.none",
            TableKind::None => return Ok(()),
            TableKind::Mbr => "disks.table.mbr",
            TableKind::Damaged => "disks.table.damaged",
        };
        self.ui.add(card, muted(Label::key(key)))?;
        Ok(())
    }

    /// One partition, or the room between two, with what can be done with it.
    fn slice_row(&mut self, card: NodeId, disk: &Disk, slice: &Slice) -> Result<(), UiError> {
        let row = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
        let pad = Padding {
            top: Some(Space::S8),
            ..Padding::NONE
        };
        let rule = Card::rule(BarEdge::Top).flex(row.padding(pad));
        let row = self.ui.add(card, rule)?;
        let text = Flex::column().gap(Space::S4);
        let text = self.ui.add_sized(row, text, Sizing::grow(1))?;
        let free = slice.role == PartRole::Free;
        let named = !slice.name.trim().is_empty() || !slice.label.trim().is_empty();
        let title = match role_key(slice.role) {
            Some(key) if free || !named => Label::key(key),
            _ => Label::data(&self.part_name(disk, slice.start)),
        };
        self.ui.add(text, Text::new(title))?;
        let facts = self.slice_facts(disk, slice, named);
        self.ui.add(text, muted(Label::data(&facts)))?;
        if disk.system || self.changing() {
            return Ok(());
        }
        let place = (disk.id.clone(), slice.start);
        if free && disk.table == TableKind::Gpt {
            let create = Button::new(Label::key("disks.part.create"));
            let node = self.ui.add(row, create.variant(ButtonVariant::Quiet))?;
            self.buttons.push((node, Target::Create(place.0, place.1)));
        } else if !offers(slice).is_empty() && disk.table == TableKind::Gpt {
            let name = self.part_name(disk, slice.start);
            let more = Label::key_with("disks.part.more", &[("name", &name)]);
            let node = self.ui.add(row, IconButton::new(IconId::More, more))?;
            self.buttons.push((node, Target::Part(place.0, place.1)));
        }
        Ok(())
    }

    /// How big a partition is and what lies in it, in one line (board DisksPartitions).
    fn slice_facts(&self, disk: &Disk, slice: &Slice, named: bool) -> String {
        let tr = self.ui.translator();
        let mut facts = vec![format_size(slice.size_bytes, tr)];
        let mut say = |label: Label| facts.push(label.resolve(tr).into_owned());
        if slice.role != PartRole::Free {
            // (of the system's own disk only the table can be read)
            if slice.content != Content::Unknown || !disk.system {
                say(content(slice));
            }
            if let Some(key) = role_key(slice.role).filter(|_| named) {
                say(Label::key(key));
            }
        }
        if slice.mounted {
            say(Label::key("disks.part.mounted"));
        }
        facts.join(" · ")
    }

    /// The menu of the partition at `start` (its button is `node`).
    pub(super) fn part_menu(&mut self, node: NodeId, id: &str, start: u64) -> Result<(), UiError> {
        let offers = self.part_offers(id, start);
        let items = offers.iter().enumerate().map(|(i, what)| {
            let item = MenuItem::new(i as u32, Label::key(offer_key(what)));
            match what {
                What::Delete { .. } => item.danger().separated(),
                _ => item,
            }
        });
        let menu = Menu::new(items.collect());
        self.ui.open_menu(node, menu)
    }

    /// The partition or the free room that begins at `start`.
    fn slice(&self, id: &str, start: u64) -> Option<&Slice> {
        let mut slices = self.plate(id)?.slices.iter();
        slices.find(|s| s.start == start)
    }

    fn part_offers(&self, id: &str, start: u64) -> Vec<What> {
        self.slice(id, start).map(offers).unwrap_or_default()
    }

    /// The bytes of the free room that begins at `start`.
    pub(super) fn free_room(&self, id: &str, start: u64) -> Option<u64> {
        let free = self.slice(id, start);
        let free = free.filter(|s| s.role == PartRole::Free);
        free.map(|s| s.size_bytes)
    }

    /// An entry of that menu was chosen.
    pub(super) fn part_chosen(&mut self, id: &str, start: u64, entry: u32) -> Result<(), UiError> {
        let mut offers = self.part_offers(id, start).into_iter();
        if let Some(what) = offers.nth(entry as usize) {
            self.ask_change(id, what);
        }
        self.rebuild()
    }

    /// A disk is being changed, or an administrator is being asked about it.
    pub(super) fn changing(&self) -> bool {
        let state = self.plates.work.as_ref().map(|w| w.state);
        matches!(state, Some(WorkState::Asking | WorkState::Running(_)))
    }

    /// Opens the question `what` about the disk `id`.
    pub(super) fn ask_change(&mut self, id: &str, what: What) {
        let Some(disk) = self.plate(id).cloned() else {
            return;
        };
        let tr = self.ui.translator();
        let name = match &what {
            What::Create { .. } => tr.t("disks.create.name_new").into_owned(),
            What::Rename { start } => {
                let slice = disk.slices.iter().find(|s| s.start == *start);
                slice.map(|s| s.name.clone()).unwrap_or_default()
            }
            _ => String::new(),
        };
        self.plates.asking = Some(Question::new(&disk, what, &name, tr.lang()));
        self.notice = None;
    }

    /// Asks the service for the disks, when the page is shown.
    pub(super) fn ask_plates(&mut self) {
        if self.plates.open {
            self.plates.waiting = true;
            self.port.ask_disks();
        }
    }

    /// Takes the disks the service answered; whether something shown changed.
    pub(super) fn take_plates(&mut self) -> bool {
        let Some(list) = self.port.disks() else {
            return false;
        };
        let changed = self.plates.waiting && self.plates.list.is_none();
        self.plates.waiting = false;
        let changed = changed || self.plates.list != list;
        self.plates.list = list;
        // a question about what is no longer there is gone too
        let there = |q: &Question| self.plate(&q.disk).is_some_and(|d| !d.system);
        if self.plates.asking.as_ref().is_some_and(|q| !there(q)) {
            self.plates.asking = None;
        }
        changed
    }
}
