//! "Other devices" on the first page: whose versions lie in the backup beside this device's, how
//! many, from when to when and how large, and the way to remove them, which asks first.

use super::view::Done;
use super::{BackupApp, Target};
use crate::others::Other;
use crate::vault::{self, Version};
use ultar_i18n::calendar::Date;
use ultar_i18n::{session, tz, units, Translator};
use ultar_ui::layout::{MainAlign, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{Button, ButtonVariant, Card, Dialog, Label, Row};

/// Most characters of a device's name that are shown.
const NAME: usize = 64;

/// The day of a moment, as the person reads dates.
fn day(unix: i64, tr: &Translator) -> String {
    let day = Date::from_unix_seconds(unix, tz::session_offset(unix));
    day.map_or_else(|_| String::new(), |day| session::date(day, tr))
}

/// What a device is called that the person called `called`.
fn name(called: &str, tr: &Translator) -> String {
    let short: String = called.chars().take(NAME).collect();
    match short.trim() {
        "" => tr.t("backup.others.nameless").into_owned(),
        name => plain_name(name).into_owned(),
    }
}

/// The text `key` about what `other` has: how many versions, from when, how large.
fn about(key: &str, other: &Other, tr: &Translator) -> Label {
    let (from, to) = (day(other.from, tr), day(other.to, tr));
    let span = Label::key_with("backup.others.span", &[("from", &from), ("to", &to)]);
    let when = match from == to {
        true => from,
        false => span.resolve(tr).into_owned(),
    };
    let (device, size) = (name(&other.called, tr), units::format_size(other.bytes, tr));
    let words = [("device", &*device), ("when", &*when), ("size", &*size)];
    Label::key_with(key, &words).count("count", other.ids.len() as i64)
}

impl BackupApp {
    /// The other devices, one line each; nothing when there are none. `free`: the backup can be
    /// worked with now.
    pub(super) fn others(&mut self, page: NodeId, free: bool) -> Done {
        let others = self.seen.kept.others.clone();
        if others.is_empty() {
            return Ok(());
        }
        self.head(page, "backup.others")?;
        let card = self.ui.add_sized(page, Card::new(), Sizing::AUTO)?;
        for (i, other) in others.iter().enumerate() {
            let tr = self.tr();
            let what = match other.bytes {
                0 => "backup.others.has",
                _ => "backup.others.sized",
            };
            let row = Row::new(Label::data(&name(&other.called, tr)));
            let row = row.sublabel(about(what, other, tr));
            let row = match i + 1 == others.len() {
                true => row.last(),
                false => row,
            };
            let row = self.ui.add(card, row)?;
            let remove = Button::new(Label::key("backup.others.remove"));
            let remove = self.ui.add(row, remove)?;
            self.targets.push((remove, Target::Remove(i)));
            self.ui.set_disabled(remove, !free)?;
        }
        self.text(page, Label::key("backup.others.what"))
    }

    /// How large a version is, and whose when it is not this device's.
    pub(super) fn whose(&self, v: &Version) -> Label {
        let tr = self.tr();
        let size = units::format_size(v.bytes, tr);
        if v.device == vault::whose(&self.seen.kept.device) {
            return Label::key_with("backup.versions.size", &[("size", &size)]);
        }
        let device = name(&v.called, tr);
        Label::key_with(
            "backup.versions.of",
            &[("size", &size), ("device", &device)],
        )
    }

    /// The question before the versions of `other` go.
    pub(super) fn ask_remove(&mut self, root: NodeId, other: &Other) -> Done {
        let tr = self.tr();
        let (title, what) = (
            about("backup.others.ask", other, tr),
            about("backup.others.ask_what", other, tr),
        );
        let dialog = self.ui.add(root, Dialog::new(title).alert())?;
        self.text(dialog, what)?;
        let row = self.row(dialog, MainAlign::End)?;
        self.button(
            row,
            "backup.others.remove",
            ButtonVariant::Danger,
            Target::Forget,
        )?;
        let keep = self.button(
            row,
            "backup.others.keep",
            ButtonVariant::Plain,
            Target::Keep,
        )?;
        self.ui.set_default_action(dialog, Some(keep))?;
        self.ui.set_cancel_action(dialog, Some(keep))?;
        self.ui.open_dialog(dialog)
    }

    /// What the other device has stays: back to its line.
    pub(super) fn leave_there(&mut self) -> Done {
        let asked = self.wish.remove.take();
        self.build()?;
        let mut others = self.seen.kept.others.iter();
        let place = asked.and_then(|a| others.position(|o| o.device == a.device));
        self.focus_on(place.map(Target::Remove))
    }
}
