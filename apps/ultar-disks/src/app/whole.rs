//! The questions before a disk is changed as a whole (boards DisksCreate, DisksDelete, DisksErase):
//! what is to be filled in, what is lost, and that an administrator is asked after it. "Cancel"
//! first, what destroys files in red.

use super::*;
use crate::change::{refusal, What};
use ultar_bus::messages::volumes_disks::EraseWay;
use ultar_i18n::units::format_size;

fn way_keys(way: EraseWay) -> (&'static str, &'static str) {
    match way {
        EraseWay::Blocks => ("disks.erase.blocks", "disks.erase.blocks_what"),
        EraseWay::Key => ("disks.erase.key", "disks.erase.key_what"),
        EraseWay::Overwrite => ("disks.erase.overwrite", "disks.erase.overwrite_what"),
    }
}

impl DisksApp {
    /// The title of the question: what is done to which disk or partition.
    fn change_title(&self, q: &Question) -> Label {
        let disk = self.plate(&q.disk);
        let whole = disk.map(|d| self.plate_name(d)).unwrap_or_default();
        let part = |start: u64| disk.map(|d| self.part_name(d, start)).unwrap_or_default();
        let (key, name) = match q.what {
            What::Table => ("disks.table.title", whole),
            What::Create { .. } => ("disks.create.title", whole),
            What::Rename { start } => ("disks.rename.title", part(start)),
            What::Grow { start, .. } => ("disks.grow.title", part(start)),
            What::Delete { start } => ("disks.delete.title", part(start)),
            What::Erase => ("disks.erase.title", whole),
        };
        Label::key_with(key, &[("name", &name)])
    }

    /// The question about a disk, as it stands.
    pub(super) fn change_question(&mut self, q: &Question) -> Result<(), UiError> {
        let compact = self.ui.size().w < COMPACT;
        let root = self.ui.root();
        let mut dialog = Dialog::new(self.change_title(q));
        if q.loses() {
            dialog = dialog.alert();
        }
        let dialog = self.ui.add(root, dialog)?;
        // the fields scroll between the title and the buttons when the window is low
        let high = (self.ui.size().h - CHROME).clamp(CHROME, BODY_MAX);
        let body = match q.what {
            What::Create { .. } => {
                let scroll = Scroll::new().flex(BODY);
                let sizing = Sizing::AUTO.with_height(high);
                let body = self.ui.add_sized(dialog, scroll, sizing)?;
                self.choices = Some(body);
                body
            }
            _ => self.ui.add(dialog, Flex::column().gap(Space::S12))?,
        };
        if q.has_name() {
            let field = TextField::new(Label::key("disks.change.name"));
            let field = self.ui.add(body, field.text(&q.name).labelled())?;
            self.buttons.push((field, Target::Name));
        }
        if let Some(most) = q.most() {
            self.size_field(body, q, most)?;
        }
        if matches!(q.what, What::Create { .. }) {
            self.new_partition(body, q, compact)?;
        }
        if q.what == What::Erase {
            self.ways(body, q)?;
        }
        self.what_is_lost(body, q)?;
        let admin = Text::new(Label::key("disks.change.admin")).color(ColorRole::TextMuted);
        self.ui.add(body, admin)?;
        self.change_buttons(dialog, q)?;
        self.ui.open_dialog(dialog)?;
        self.change_errors()
    }

    fn size_field(&mut self, body: NodeId, q: &Question, most: u64) -> Result<(), UiError> {
        let field = TextField::new(Label::key("disks.change.size"));
        let field = self.ui.add(body, field.text(&q.size).labelled())?;
        self.buttons.push((field, Target::Size));
        let most = format_size(most, self.ui.translator());
        let hint = Label::key_with("disks.change.size_hint", &[("max", &most)]);
        let hint = Text::new(hint).color(ColorRole::TextMuted);
        self.ui.add(body, hint)?;
        Ok(())
    }

    /// The file system of a new partition and whether it gets a password, as in the question
    /// before formatting.
    fn new_partition(&mut self, body: NodeId, q: &Question, compact: bool) -> Result<(), UiError> {
        self.fs_choice(body, q.fs, compact)?;
        let encrypt = Checkbox::new(Label::key("disks.format.encrypt"), q.encrypt)
            .sublabel(Label::key("disks.change.encrypt_what"));
        let encrypt = self.ui.add(body, encrypt)?;
        self.buttons.push((encrypt, Target::Encrypt));
        Ok(())
    }

    /// The ways this disk can be erased, the most thorough first.
    fn ways(&mut self, body: NodeId, q: &Question) -> Result<(), UiError> {
        let ways = self.plate(&q.disk).map(|d| d.erase.clone());
        let ways = ways.unwrap_or_default();
        let names = ways.iter().map(|w| Label::key(way_keys(*w).0)).collect();
        let mut group = RadioGroup::new(Label::key("disks.erase.way"), names);
        group = group.layout(RadioLayout::Cards);
        for (i, way) in ways.iter().enumerate() {
            group = group.detail(i, Label::key(way_keys(*way).1));
        }
        let chosen = ways.iter().position(|w| *w == q.way).unwrap_or(0);
        let node = self.ui.add(body, group.selected(chosen))?;
        self.buttons.push((node, Target::Way));
        Ok(())
    }

    fn what_is_lost(&mut self, body: NodeId, q: &Question) -> Result<(), UiError> {
        if !q.loses() {
            return Ok(());
        }
        let key = match q.what {
            What::Delete { .. } => "disks.delete.lost",
            _ => "disks.table.lost",
        };
        let warn = InfoBar::new(Tone::Danger, Label::key(key));
        let warn = warn.message(Label::key("disks.change.undo"));
        self.ui.add(body, warn)?;
        Ok(())
    }

    fn change_buttons(&mut self, dialog: NodeId, q: &Question) -> Result<(), UiError> {
        let row = Flex::row().wrap().gap(Space::S8).main(MainAlign::End);
        let row = self.ui.add(dialog, row)?;
        let cancel = Button::new(Label::key("disks.confirm.cancel"));
        let cancel = self.ui.add(row, cancel.variant(ButtonVariant::Plain))?;
        self.buttons.push((cancel, Target::Cancel));
        let mut go = Button::new(Label::key(q.go_key())).variant(ButtonVariant::Primary);
        if q.loses() {
            go = go.variant(ButtonVariant::Danger).icon(IconId::Trash);
        }
        let go = self.ui.add(row, go)?;
        self.buttons.push((go, Target::Change));
        self.ui.set_cancel_action(dialog, Some(cancel))
    }

    /// What does not fit is said below its field, and the button waits for it.
    fn change_errors(&mut self) -> Result<(), UiError> {
        let Some(q) = self.plates.asking.clone() else {
            return Ok(());
        };
        if let Some(field) = self.button(&Target::Name) {
            let most = [("max", "36")];
            let error = q.name_error();
            let error = error.map(|key| Label::key_with(key, &most));
            self.ui.set_error(field, error)?;
        }
        if let (Some(field), Some(most)) = (self.button(&Target::Size), q.most()) {
            let most = format_size(most, self.ui.translator());
            let error = q.size_error();
            let error = error.map(|key| Label::key_with(key, &[("max", &most)]));
            self.ui.set_error(field, error)?;
        }
        if let Some(go) = self.button(&Target::Change) {
            self.ui.set_disabled(go, q.wish().is_none())?;
        }
        Ok(())
    }

    /// Something in the question was typed or chosen.
    pub(super) fn change_edited(
        &mut self,
        node: NodeId,
        target: &Target,
        kind: &ActionKind,
    ) -> Result<(), UiError> {
        let typed = match kind {
            ActionKind::TextChanged => Some(self.ui.text(node)?.to_owned()),
            _ => None,
        };
        let asking = self.plates.asking.as_ref();
        let disk = asking.and_then(|q| self.plate(&q.disk));
        let ways = disk.map(|d| d.erase.clone()).unwrap_or_default();
        let Some(q) = self.plates.asking.as_mut() else {
            return Ok(());
        };
        match (target, kind, typed) {
            (Target::Name, _, Some(text)) => q.name = text,
            (Target::Size, _, Some(text)) => q.size = text,
            (Target::Encrypt, ActionKind::Toggled(on), _) => q.encrypt = *on,
            (Target::FileSystem, ActionKind::Selected(i), _) => {
                q.fs = FILE_SYSTEMS.get(*i).copied().unwrap_or(q.fs);
            }
            (Target::Way, ActionKind::Selected(i), _) => {
                q.way = ways.get(*i).copied().unwrap_or(q.way);
            }
            (_, ActionKind::Submitted, _) => return self.change_go(),
            _ => {}
        }
        self.change_errors()
    }

    /// The button of the question: the service is asked, and it asks an administrator.
    pub(super) fn change_go(&mut self) -> Result<(), UiError> {
        let wish = self.plates.asking.as_ref().and_then(Question::wish);
        let Some(wish) = wish else {
            return Ok(());
        };
        let disk = self.plate(&wish.disk).map(|d| self.plate_name(d));
        self.plates.asking = None;
        let refused = refusal(self.port.change(&wish));
        self.plates.mine = refused.is_none();
        self.notice = refused.map(|key| (key, disk.unwrap_or_default()));
        self.rebuild()
    }
}
