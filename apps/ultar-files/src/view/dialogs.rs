//! Dialogs over the window: rename, confirm (empty trash, delete for good), properties,
//! name conflicts, a busy drive, failures (permission errors said plainly) and the install
//! sheet for apps from other systems ([`super::foreign`]).

use super::overview::where_of;
use super::Built;
use crate::action::Target;
use crate::fs::{Fs, Kind, Loc};
use crate::model::{file_kind, Dialog as D, State};
use ultar_ui::layout::{Flex, MainAlign, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Row, Text, TextField};

/// Adds and opens the dialog of `s`, if any.
pub fn build(ui: &mut Ui, b: &mut Built, s: &State, fs: &Fs) -> Result<(), UiError> {
    let Some(d) = &s.dialog else { return Ok(()) };
    let root = ui.root();
    let (title, alert) = heading(d);
    let mut dialog = Dialog::new(title);
    if alert {
        dialog = dialog.alert();
    }
    let id = ui.add(root, dialog)?;
    b.dialog = Some(id);
    if matches!(d, D::Text(_)) {
        // the app fills it: what was read is in its card
        return Ok(());
    }
    body(ui, b, id, s, d, fs)?;
    let ok = buttons(ui, b, id, d)?;
    ui.set_default_action(id, ok)?;
    ui.open_dialog(id)?;
    if let Some(field) = b.rename {
        ui.focus(field)?;
    }
    Ok(())
}

/// The title of the dialog `d`, and whether it is an alert.
fn heading(d: &D) -> (Label, bool) {
    match d {
        D::Rename(loc) => (
            Label::key_with("files.rename.title", &[("name", &display_name(loc))]),
            false,
        ),
        D::ConfirmEmpty => (Label::key("files.empty_trash.title"), true),
        D::ConfirmPurge(ids) => (
            Label::key_count("files.purge.title", "count", ids.len() as i64),
            true,
        ),
        D::Properties(loc) => (
            Label::key_with("files.properties.title", &[("name", &display_name(loc))]),
            false,
        ),
        D::Conflict(_, to) => (
            Label::key_with("files.conflict.title", &[("name", &display_name(to))]),
            true,
        ),
        D::Replace(loc) => (
            Label::key_with("files.conflict.title", &[("name", &display_name(loc))]),
            true,
        ),
        D::DriveBusy(_) => (Label::key("files.busy.title"), true),
        D::Failed(e, n) => (Label::key_count(e.key(), "count", *n as i64), true),
        D::Foreign(sheet) => (super::foreign::title(sheet), false),
        D::Password(loc, ..) => (
            Label::key_with("files.password.title", &[("name", &display_name(loc))]),
            false,
        ),
        D::Pack(p) => (super::packing::title(p), false),
        D::Format(_, name) => (
            Label::key_with("files.format.title", &[("name", name)]),
            true,
        ),
        D::Contents(loc, _) => (
            Label::key_with("files.contents.title", &[("name", &display_name(loc))]),
            false,
        ),
        D::Glance(loc, _) => (Label::data(&display_name(loc)), false),
        D::Text(loc) => (
            Label::key_with("files.text.title", &[("name", &display_name(loc))]),
            false,
        ),
    }
}

fn display_name(loc: &Loc) -> String {
    match loc.name() {
        Some(name) => plain_name(name).into_owned(),
        None => loc.area.name(),
    }
}

fn text(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    ui.add(parent, Text::new(label).color(ColorRole::TextMuted))
}

fn body(ui: &mut Ui, b: &mut Built, id: NodeId, s: &State, d: &D, fs: &Fs) -> Result<(), UiError> {
    match d {
        D::Rename(loc) => {
            let name = loc.name().unwrap_or_default();
            let field = TextField::new(Label::key("files.rename.field"))
                .text(name)
                .labelled();
            let field = ui.add(id, field)?;
            b.rename = Some(b.mark(field, Target::RenameField));
        }
        D::ConfirmEmpty => {
            text(
                ui,
                id,
                Label::key_count("files.empty_trash.message", "count", s.items.len() as i64),
            )?;
        }
        D::ConfirmPurge(_) => {
            text(ui, id, Label::key("files.purge.message"))?;
        }
        D::Conflict(..) => {
            text(ui, id, Label::key("files.conflict.message"))?;
        }
        D::Replace(_) => {
            text(ui, id, Label::key("files.pick.replace"))?;
        }
        D::DriveBusy(_) => {
            text(ui, id, Label::key("files.busy.message"))?;
        }
        D::Failed(e, _) => {
            text(ui, id, Label::key(hint(*e)))?;
        }
        D::Properties(loc) => properties(ui, id, fs, loc, s)?,
        D::Foreign(sheet) => super::foreign::body(ui, b, id, sheet)?,
        D::Pack(p) => super::packing::body(ui, b, id, p)?,
        D::Contents(_, listing) => {
            contents(ui, Some(b), id, listing)?;
            text(ui, id, Label::key("files.contents.beside"))?;
        }
        D::Glance(loc, look) => {
            super::glance::body(ui, id, look, |ui| properties(ui, id, fs, loc, s))?
        }
        D::Password(_, _, wrong) => {
            text(ui, id, Label::key("files.password.message"))?;
            let field = TextField::password(Label::key("files.password.field")).labelled();
            let field = ui.add(id, field)?;
            if *wrong {
                // board ArchivePassword: the error under the field, not "could not be opened"
                ui.set_error(field, Some(Label::key("files.password.wrong")))?;
            }
            b.rename = Some(b.mark(field, Target::RenameField));
        }
        D::Format(..) => {
            text(ui, id, Label::key("files.format.message"))?;
            text(ui, id, Label::key("files.format.flash"))?;
        }
        D::Text(_) => {}
    }
    Ok(())
}

/// What to do about an error, in plain words.
pub fn hint(e: crate::fs::FsError) -> &'static str {
    use crate::fs::FsError as E;
    match e {
        E::Permission => "files.hint.permission",
        E::NoSpace => "files.hint.no_space",
        E::Link => "files.hint.link",
        E::NoArea => "files.hint.no_area",
        E::Exists | E::BadName => "files.hint.name",
        // (trying again would change nothing)
        E::Memory => "files.hint.memory",
        E::BadArchive => "files.hint.bad_archive",
        _ => "files.hint.retry",
    }
}

/// Rows of the properties dialog, read from the file system.
/// Rows of an archive's entries a dialog shows (the count says how many there are).
const SHOWN: usize = 14;

/// What an archive holds: how many entries, and the first of them with their sizes; with `b`
/// (the dialog "Show contents", board ArchivePeek) every file has its own "Extract".
pub(super) fn contents(
    ui: &mut Ui,
    mut b: Option<&mut Built>,
    dialog: NodeId,
    listing: &crate::fs::archive_more::Listing,
) -> Result<(), UiError> {
    let key = if listing.more {
        "files.contents.more"
    } else {
        "files.contents.count"
    };
    text(
        ui,
        dialog,
        Label::key_count(key, "count", listing.entries.len() as i64),
    )?;
    for (i, entry) in listing.entries.iter().enumerate().take(SHOWN) {
        let size = if entry.folder {
            String::new()
        } else {
            ultar_i18n::units::format_size(entry.size, ui.translator())
        };
        let row = ui.add(dialog, Flex::row().gap(Space::S12))?;
        ui.add_sized(row, Text::new(Label::name(&entry.path)), Sizing::grow(1))?;
        ui.add(
            row,
            Text::new(Label::data(&size)).color(ColorRole::TextMuted),
        )?;
        if let (Some(b), false) = (b.as_deref_mut(), entry.folder) {
            let one = Button::new(Label::key("files.contents.extract"))
                .variant(ButtonVariant::Quiet)
                .icon(ultar_ui::icon::IconId::Download);
            let one = ui.add(row, one)?;
            b.mark(one, Target::PeekEntry(i));
        }
    }
    let rest = listing.entries.len().saturating_sub(SHOWN);
    if rest > 0 {
        text(
            ui,
            dialog,
            Label::key_count("files.contents.rest", "count", rest as i64),
        )?;
    }
    Ok(())
}

fn properties(ui: &mut Ui, dialog: NodeId, fs: &Fs, loc: &Loc, s: &State) -> Result<(), UiError> {
    let Ok(e) = fs.stat(loc) else {
        return text(ui, dialog, Label::key("files.error.not_found")).map(|_| ());
    };
    let tr = ui.translator();
    let kind = tr.t(file_kind(&e).key()).into_owned();
    let size = if e.kind == Kind::File {
        ultar_i18n::units::format_size(e.size, tr)
    } else {
        String::new()
    };
    let date = super::items::date(e.modified, s.outside.date_order, tr);
    let place = match loc.parent() {
        Some(_) => where_of(ui, s, loc),
        None => String::new(),
    };
    let mode = mode_text(e.mode);
    let mut rows = vec![
        ("files.prop.kind", kind),
        ("files.prop.size", size),
        ("files.prop.modified", date),
        ("files.prop.place", place),
        ("files.prop.mode", mode),
    ];
    if let Some(t) = s
        .items
        .iter()
        .find(|i| Some(i.entry.name.as_str()) == loc.name())
        .and_then(|i| i.trashed.as_ref())
    {
        rows.push(("files.prop.origin", where_of(ui, s, &t.origin)));
    }
    for (key, value) in rows.into_iter().filter(|(_, v)| !v.is_empty()) {
        ui.add(
            dialog,
            Row::new(Label::key(key)).sublabel(Label::data(&value)),
        )?;
    }
    Ok(())
}

/// `rwxr-x---` of the permission bits.
pub fn mode_text(mode: u32) -> String {
    (0..9)
        .map(|i| {
            let bit = 1 << (8 - i);
            match (mode & bit != 0, i % 3) {
                (false, _) => '-',
                (true, 0) => 'r',
                (true, 1) => 'w',
                (true, _) => 'x',
            }
        })
        .collect()
}

/// The keys of a dialog's buttons: cancel, the second choice, the main one, and whether the
/// main one is dangerous.
type Answers = (
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    bool,
);

fn answers(d: &D) -> Answers {
    match d {
        D::Rename(_) => (Some("files.cancel"), None, Some("files.cmd.rename"), false),
        D::Password(..) => (
            Some("files.cancel"),
            None,
            Some("files.password.open"),
            false,
        ),
        D::Pack(_) => (Some("files.cancel"), None, Some("files.pack.go"), false),
        D::ConfirmEmpty => (
            Some("files.cancel"),
            None,
            Some("files.cmd.empty_trash"),
            true,
        ),
        D::ConfirmPurge(_) => (Some("files.cancel"), None, Some("files.cmd.purge"), true),
        D::Contents(..) => (
            Some("files.close"),
            None,
            Some("files.contents.extract_all"),
            false,
        ),
        D::Properties(_) | D::Failed(..) | D::Glance(..) | D::Text(_) => {
            (Some("files.close"), None, None, false)
        }
        D::Conflict(..) => (
            Some("files.conflict.skip"),
            Some("files.conflict.keep_both"),
            Some("files.conflict.replace"),
            true,
        ),
        D::Replace(_) => (
            Some("files.cancel"),
            None,
            Some("files.conflict.replace"),
            true,
        ),
        D::DriveBusy(_) => (Some("files.cancel"), None, Some("files.busy.retry"), false),
        D::Format(..) => (
            Some("files.cancel"),
            Some("files.format.quick"),
            Some("files.format.full"),
            true,
        ),
        D::Foreign(sheet) => {
            let (close, ok) = super::foreign::buttons(sheet);
            (Some(close), None, ok, false)
        }
    }
}

fn buttons(ui: &mut Ui, b: &mut Built, id: NodeId, d: &D) -> Result<Option<NodeId>, UiError> {
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let (cancel, alt, ok, danger) = answers(d);
    let mut add = |key: &str, target: Target, variant: ButtonVariant| -> Result<NodeId, UiError> {
        let id = ui.add(row, Button::new(Label::key(key)).variant(variant))?;
        Ok(b.mark(id, target))
    };
    let cancel = cancel
        .map(|k| add(k, Target::DialogCancel, ButtonVariant::Plain))
        .transpose()?;
    alt.map(|k| add(k, Target::DialogAlt, ButtonVariant::Plain))
        .transpose()?;
    let variant = if danger {
        ButtonVariant::Danger
    } else {
        ButtonVariant::Primary
    };
    let ok = ok.map(|k| add(k, Target::DialogOk, variant)).transpose()?;
    ui.set_cancel_action(id, cancel)?;
    Ok(ok.or(cancel))
}
