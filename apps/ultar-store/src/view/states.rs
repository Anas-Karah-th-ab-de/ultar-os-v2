//! The page states of the board "SurfaceStates" (dark, Arabic): loading, no
//! search results, offline, error with reason, not enough space. Each panel
//! is built exactly as drawn: icon, title, reason, buttons.

use super::{chrome, column, muted, no_space_app, no_space_open, rows, size_text};
use super::{is_compact, HitMap};
use crate::action::StoreAction;
use crate::state::{Area, Store, Surface};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, TextAlign};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Checkbox, Dialog, Icon, InfoBar, Label, List, Text, Tone,
};

/// The body dispatch: which surface the user sees right now.
pub(crate) fn surface_body(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    if no_space_open(store) {
        return no_space_panel(ui, parent, store, hits);
    }
    match &store.surface {
        Surface::Loading => loading_panel(ui, parent),
        Surface::Error { key } => error_panel(ui, parent, store, hits, key),
        Surface::Offline => offline_panel(ui, parent, store, hits),
        Surface::Ready => {
            if store.area == Area::Search
                && !store.query.is_empty()
                && crate::update::visible_results(store).is_empty()
            {
                return no_results_panel(ui, parent, store, hits);
            }
            chrome::page(ui, parent, store, hits)
        }
    }
}

/// Loading: centred progress ring with the store's loading line (panel 1).
pub(crate) fn loading_panel(ui: &mut Ui, parent: NodeId) -> Result<(), UiError> {
    centered(ui, parent, |ui, inner| {
        // The indeterminate ring is the board's `ring` glyph, animating.
        ui.add_sized(
            inner,
            ultar_ui::widgets::Progress::new(Label::key("store.state.loading")),
            Sizing::width(Space::S24.points()),
        )?;
        ui.add(
            inner,
            Text::new(Label::key("store.state.loading")).color(ColorRole::TextMuted),
        )?;
        Ok(())
    })
}

/// A centred column for the state panels.
pub(crate) fn centered(
    ui: &mut Ui,
    parent: NodeId,
    f: impl FnOnce(&mut Ui, NodeId) -> Result<(), UiError>,
) -> Result<(), UiError> {
    let inner = ui.add_sized(
        parent,
        Flex::column()
            .gap(Space::S12)
            .main(MainAlign::Center)
            .cross(CrossAlign::Center),
        Sizing::grow(1),
    )?;
    f(ui, inner)
}

/// No results for «query» (panel 2): icon, question, hint, `store.search.clear`.
pub(crate) fn no_results_panel(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    centered(ui, parent, |ui, inner| {
        ui.add(inner, Icon::new(IconId::Search).color(ColorRole::TextMuted))?;
        // The person's words may be long: the lines break in the middle of the page.
        let query = [("query", store.query.as_str())];
        let title = Text::new(Label::key_with("store.search.no-results", &query))
            .spec(TextSpec::title(TypeSize::S17).overflow(Overflow::Wrap))
            .align(TextAlign::Center);
        ui.add(inner, title)?;
        let ext = [("ext", ".xlsx")];
        let hint = Text::new(Label::key_with("store.search.no-results-hint", &ext))
            .color(ColorRole::TextMuted)
            .align(TextAlign::Center);
        ui.add(inner, hint)?;
        let line = ui.add(inner, Flex::row().gap(Space::S8))?;
        let clear = ui.add(line, Button::new(Label::key("store.search.clear")))?;
        hits.bind(clear, StoreAction::SearchClear);
        Ok(())
    })
}

/// The installed list of the offline and error panels (panels 3 and 4).
fn installed_list(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    ui.add(
        parent,
        Text::new(Label::key("store.installed.header")).spec(TextSpec::title(TypeSize::S17)),
    )?;
    let list = ui.add_sized(
        parent,
        List::new().name(Label::key("store.installed.header")),
        Sizing::grow(1),
    )?;
    for entry in &store.installed {
        rows::launch_row(ui, hits, list, store, &entry.id)?;
    }
    Ok(())
}

/// Offline (panel 3): warning banner + retry inside it, installed list,
/// offline sources row with `store.offline` ("Browse").
pub(crate) fn offline_panel(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let body = column(ui, parent, Space::S12, Sizing::grow(1))?;
    let bar = ui.add(
        body,
        InfoBar::new(Tone::Warning, Label::key("store.offline.banner.title"))
            .message(Label::key("store.offline.banner.desc")),
    )?;
    let retry = ui.add(bar, Button::new(Label::key("store.retry")))?;
    hits.bind(retry, StoreAction::Retry);
    installed_list(ui, body, store, hits)?;
    // Board row: usb icon · "Offline sources / USB stick: signed catalogue" · Browse.
    let src = ui.add(body, Flex::row().gap(Space::S12).cross(CrossAlign::Center))?;
    ui.add(src, Icon::new(IconId::Usb).color(ColorRole::TextMuted))?;
    let src_text = ui.add_sized(src, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    ui.add(src_text, Text::new(Label::key("store.offline.sources")))?;
    muted(ui, src_text, Label::key("store.offline.usb"), TypeSize::S13)?;
    let browse = ui.add(src, Button::new(Label::key("store.offline.browse")))?;
    hits.bind(browse, StoreAction::Offline);
    Ok(())
}

/// Error with reason (panel 4): banner with cause, `store.retry` + `store.log`
/// below, installed list under that.
pub(crate) fn error_panel(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
    key: &str,
) -> Result<(), UiError> {
    let body = column(ui, parent, Space::S12, Sizing::grow(1))?;
    // The reason is shown resolved, never as a bare key.
    let reason = ui.translator().t(key).into_owned();
    ui.add(
        body,
        InfoBar::new(Tone::Danger, Label::key("store.error.title")).message(Label::key_with(
            "store.error.reason",
            &[("reason", &reason)],
        )),
    )?;
    let row = ui.add(body, Flex::row().gap(Space::S8))?;
    let retry = ui.add(row, Button::new(Label::key("store.retry")))?;
    hits.bind(retry, StoreAction::Retry);
    let log = ui.add(row, Button::new(Label::key("store.log")))?;
    hits.bind(log, StoreAction::Log);
    if let Some(path) = &store.log_saved {
        muted(
            ui,
            body,
            Label::key_with("store.log.saved", &[("path", path)]),
            TypeSize::S13,
        )?;
    }
    installed_list(ui, body, store, hits)?;
    Ok(())
}

/// Not enough space (panel 5): warning banner with required/available, the
/// checkbox list of what can be freed, the note, Cancel / Free-and-go
/// (`store.free.item`, `store.free.cancel`, `store.free.go`).
pub(crate) fn no_space_panel(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let body = column(ui, parent, Space::S12, Sizing::grow(1))?;
    // a catalogue without the installed size: the number is the least, and says so
    let least = no_space_app(store).is_some_and(|app| store.needs_more(app));
    let sizes = match store.free.required {
        Some(_) if least => "store.nospace.sizes.least",
        _ => "store.nospace.sizes",
    };
    ui.add(
        body,
        InfoBar::new(
            Tone::Warning,
            Label::key_with(
                "store.nospace.title",
                &[("name", &no_space_name(store, ui))],
            ),
        )
        .message(Label::key_with(
            sizes,
            &[
                ("required", &size_text(store.free.required, ui)),
                ("available", &size_text(store.free.available, ui)),
            ],
        )),
    )?;
    if store.free.entries.is_empty() {
        if store.free.awaited {
            // the launcher's answer is there in a moment (`crate::patience`)
            return Ok(());
        }
        return nothing_to_free(ui, body, hits);
    }
    ui.add(
        body,
        Text::new(Label::key("store.free.heading")).spec(TextSpec::title(TypeSize::S17)),
    )?;
    free_lines(ui, body, store, hits)?;
    muted(ui, body, Label::key("store.free.note"), TypeSize::S13)?;
    answers(ui, body, hits, "store.free.go", StoreAction::FreeGo)
}

/// "Cancel" and the answer that is meant (`key`), at the end of the line. On a phone they stand one
/// below the other over the whole width, the one that is meant on top (as on the board
/// CompactCameraMic): side by side its words had no room.
fn answers(
    ui: &mut Ui,
    body: NodeId,
    hits: &mut HitMap,
    key: &str,
    meant: StoreAction,
) -> Result<(), UiError> {
    let button = |key: &str, look| Button::new(Label::key(key)).variant(look);
    let cancel = (
        button("store.free.cancel", ButtonVariant::Plain),
        StoreAction::FreeCancel,
    );
    let meant = (button(key, ButtonVariant::Primary), meant);
    let (line, both) = match is_compact(ui) {
        true => (Flex::column(), [meant, cancel]),
        false => (Flex::row().main(MainAlign::End), [cancel, meant]),
    };
    let line = ui.add(body, line.gap(Space::S8))?;
    for (button, action) in both {
        let node = ui.add(line, button)?;
        hits.bind(node, action);
    }
    Ok(())
}

/// One checkbox line per thing that can be freed, with its size (`store.free.item`). On a phone
/// its name goes on in a second line instead of ending in "…".
fn free_lines(ui: &mut Ui, body: NodeId, store: &Store, hits: &mut HitMap) -> Result<(), UiError> {
    let phone = is_compact(ui);
    let items_box = ui.add(body, if phone { Card::new() } else { Card::padded() })?;
    let items_col = ui.add_sized(items_box, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    for entry in &store.free.entries {
        let size = Text::new(Label::data(&size_text(entry.size, ui))).color(ColorRole::TextMuted);
        let check = Checkbox::new(Label::key(free_item_key(&entry.id)), entry.selected);
        let check = if phone {
            let row = ui.add(items_col, check.wide())?;
            ui.add(row, size)?;
            row
        } else {
            let row = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
            let line = ui.add(items_col, row)?;
            let check = ui.add_sized(line, check, Sizing::grow(1))?;
            ui.add(line, size)?;
            check
        };
        hits.bind(check, StoreAction::FreeItem(entry.id.clone()));
    }
    Ok(())
}

/// The launcher has nothing it could free by itself: the surface says so and offers the
/// way to Settings › Storage (`store.storage.open`) next to Cancel – no "free" button that
/// would free nothing.
fn nothing_to_free(ui: &mut Ui, body: NodeId, hits: &mut HitMap) -> Result<(), UiError> {
    muted(ui, body, Label::key("store.free.none"), TypeSize::S15)?;
    answers(
        ui,
        body,
        hits,
        "store.storage.open",
        StoreAction::OpenStorage,
    )
}

fn no_space_name(store: &Store, ui: &Ui) -> String {
    let id = no_space_app(store).unwrap_or_default();
    match store.entry(id) {
        Some(app) => crate::view::loc_label(&app.name, ui)
            .resolve(ui.translator())
            .into_owned(),
        None => id.to_string(),
    }
}

pub(crate) fn free_item_key(id: &str) -> String {
    format!("store.free.item.{id}")
}

/// The removal confirmation (APP-RULES §6: dangerous actions ask first):
/// "Remove {name}?" with keep-data / delete-data / cancel. Nothing is
/// removed before the user answers.
pub(crate) fn remove_dialog(
    ui: &mut Ui,
    store: &Store,
    hits: &mut HitMap,
    app: &str,
) -> Result<(), UiError> {
    let name = super::resolved_name(store, app, ui);
    let dialog = ui.add(
        ui.root(),
        Dialog::new(Label::key_with("store.remove.dialog", &[("name", &name)])).alert(),
    )?;
    let desc = Label::key("store.remove.dialog.desc");
    muted(ui, dialog, desc, TypeSize::S15)?;
    // One below the other: side by side the three answers are wider than the dialog, and
    // "Cancel" was the one that fell out of it.
    let row = ui.add(dialog, Flex::column().gap(Space::S8))?;
    let keep = ui.add(
        row,
        Button::new(Label::key("store.remove.keep-data")).variant(ButtonVariant::Danger),
    )?;
    hits.bind(
        keep,
        StoreAction::RemoveConfirmed {
            app: app.to_string(),
            keep_data: true,
        },
    );
    let delete = ui.add(
        row,
        Button::new(Label::key("store.remove.delete-data")).variant(ButtonVariant::Danger),
    )?;
    hits.bind(
        delete,
        StoreAction::RemoveConfirmed {
            app: app.to_string(),
            keep_data: false,
        },
    );
    let cancel = ui.add(row, Button::new(Label::key("store.remove.cancel")))?;
    hits.bind(cancel, StoreAction::RemoveCancelled);
    ui.open_dialog(dialog)?;
    // Escape and Enter both take the safe way out: nothing is removed.
    ui.set_cancel_action(dialog, Some(cancel))?;
    ui.set_default_action(dialog, Some(cancel))
}
