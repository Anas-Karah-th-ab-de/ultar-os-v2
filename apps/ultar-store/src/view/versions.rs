//! The card "Versions" of an installed app and the question before going back (board
//! *StoreVersions*, OFFEN-PLAN 2.13): each version the launcher installed, newest first –
//! installed, kept on this device (with "Go back to …") or not kept – and "Go back to
//! <app> <version>?" (data stays). Going back itself is the launcher's, after an
//! administrator confirmed it in the system dialog.

use super::{resolved_name, HitMap};
use crate::action::StoreAction;
use crate::state::Store;
use crate::versions::{Kept, VersionRow};
use ultar_i18n::datefmt::{format_date_long, MonthNames};
use ultar_i18n::Date;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, Card, Dialog, Label, Row, Text, Tone};

/// The card, when the launcher named versions of `app`.
pub(crate) fn card(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    app: &str,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let installed = store.installed_app(app).map(|a| a.version.clone());
    let Some(rows) = store
        .page
        .history_of(app)
        .map(|h| h.rows(installed.as_deref()))
        .filter(|r| !r.is_empty())
    else {
        return Ok(());
    };
    let card = ui.add(parent, Card::new().flex(Flex::column().gap(Space::S4)))?;
    ui.add(
        card,
        Text::new(Label::key("store.versions")).spec(TextSpec::title(TypeSize::S17)),
    )?;
    ui.add(
        card,
        Text::new(Label::key("store.versions.sub")).color(ColorRole::TextMuted),
    )?;
    let last = rows.len() - 1;
    for (i, row) in rows.iter().enumerate() {
        version_row(ui, card, store, app, row, i == last, hits)?;
    }
    Ok(())
}

fn version_row(
    ui: &mut Ui,
    card: NodeId,
    store: &Store,
    app: &str,
    v: &VersionRow,
    last: bool,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let date = date_text(v.at, ui);
    let (sub, badge) = match v.kept {
        Kept::Installed => (
            "store.versions.installed.sub",
            Some(
                Badge::new(Label::key("store.versions.installed"))
                    .tone(Tone::Success)
                    .with(IconId::Check),
            ),
        ),
        Kept::Kept => ("store.versions.kept.sub", None),
        Kept::Gone => (
            "store.versions.gone.sub",
            Some(Badge::new(Label::key("store.versions.gone"))),
        ),
    };
    let mut line = Row::new(Label::key_with(
        "store.versions.version",
        &[("version", &v.version)],
    ))
    .sublabel(Label::key_with(sub, &[("date", &date)]));
    if last {
        line = line.last();
    }
    let line = ui.add(card, line)?;
    if let Some(badge) = badge {
        ui.add(line, badge)?;
    }
    if v.kept == Kept::Kept {
        let back = Button::new(Label::key_with(
            "store.rollback",
            &[("version", &v.version)],
        ))
        .icon(IconId::Reload);
        let back = ui.add(line, back)?;
        super::bind_operation(
            ui,
            hits,
            store,
            back,
            StoreAction::Rollback(app.to_string()),
        )?;
    }
    Ok(())
}

/// "20 December 2026" in the language of the Store (UTC: the launcher's clock).
fn date_text(at: u64, ui: &Ui) -> String {
    let secs = i64::try_from(at).unwrap_or(i64::MAX);
    match Date::from_unix_seconds(secs, 0) {
        Ok(date) => format_date_long(date, MonthNames::Levantine, ui.translator()),
        Err(_) => super::DASH.to_string(),
    }
}

/// "Go back to <app> <version>?" – the newer version is removed, the data stays; Escape and
/// Enter take the safe way out.
pub(crate) fn rollback_dialog(
    ui: &mut Ui,
    store: &Store,
    hits: &mut HitMap,
    app: &str,
) -> Result<(), UiError> {
    let name = resolved_name(store, app, ui);
    let back = store
        .page
        .rollback_version(app)
        .unwrap_or_default()
        .to_string();
    let now = store
        .installed_app(app)
        .map(|a| a.version.clone())
        .unwrap_or_default();
    let args = [
        ("name", name.as_str()),
        ("version", back.as_str()),
        ("now", now.as_str()),
    ];
    let dialog = ui.add(
        ui.root(),
        Dialog::new(Label::key_with("store.rollback.dialog", &args)).alert(),
    )?;
    ui.add(
        dialog,
        Text::new(Label::key_with("store.rollback.dialog.desc", &args)).color(ColorRole::TextMuted),
    )?;
    let row = ui.add(
        dialog,
        Flex::row()
            .gap(Space::S8)
            .cross(CrossAlign::Center)
            .main(ultar_ui::layout::MainAlign::End),
    )?;
    let cancel = ui.add_sized(
        row,
        Button::new(Label::key("store.rollback.cancel")),
        Sizing::AUTO,
    )?;
    hits.bind(cancel, StoreAction::RollbackCancelled);
    let go = ui.add(
        row,
        Button::new(Label::key("store.rollback.confirm")).variant(ButtonVariant::Primary),
    )?;
    hits.bind(go, StoreAction::RollbackConfirmed(app.to_string()));
    ui.open_dialog(dialog)?;
    ui.set_cancel_action(dialog, Some(cancel))?;
    ui.set_default_action(dialog, Some(cancel))
}
