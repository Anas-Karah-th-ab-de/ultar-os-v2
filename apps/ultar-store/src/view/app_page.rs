//! The app page (board CompactStoreApp, DESKTOP-SPEC §7.3): icon, name,
//! publisher, the one main action (Install → progress with percent → Open ·
//! Remove), size/version/source, description and the permissions in plain
//! words. The page is built the same in both layouts; the wide layout puts
//! it into the content column.

use super::{
    app_name, icon_by_name, loc_label, main_action, muted, running_progress, size_text, HitMap,
    MainAction,
};
use crate::action::StoreAction;
use crate::catalog::CatalogApp;
use crate::state::Store;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Icon, IconButton, Label, List, ListItem, Text,
};

pub(crate) fn build(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let Some(id) = store.open_app.clone() else {
        return Ok(());
    };
    let Some(app) = store.entry(&id).cloned() else {
        return installed_only_page(ui, parent, store, &id, hits);
    };
    page_header(ui, parent, store, &app, hits)?;
    main_button_row(ui, parent, store, &app, hits)?;
    super::component::lines(ui, parent, store, &app.id)?;
    if let Some(err) = failed_reason(store, &app.id) {
        ui.add(parent, Text::new(Label::key(err)).color(ColorRole::Danger))?;
        storage_button(ui, parent, store, hits)?;
    }
    stats_row(ui, parent, store, &app)?;
    super::versions::card(ui, parent, store, &app.id, hits)?;
    muted(ui, parent, loc_label(&app.description, ui), TypeSize::S15)?;
    if !app.requires.is_empty() {
        requires_row(ui, parent, store, &app, hits)?;
    }
    permissions_card(ui, parent, store, &app)?;
    muted(ui, parent, Label::key("store.note.app-page"), TypeSize::S13)?;
    Ok(())
}

/// Back button + icon tile (48 box, centred 24 icon) + name + publisher.
fn page_header(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    app: &CatalogApp,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let back = ui.add(
        parent,
        IconButton::new(IconId::Back, Label::key("store.aria.back")),
    )?;
    hits.bind(back, StoreAction::Back);
    let head = ui.add(
        parent,
        Flex::row().gap(Space::S12).cross(CrossAlign::Center),
    )?;
    let tile = ui.add_sized(
        head,
        Card::new().flex(
            Flex::column()
                .main(ultar_ui::layout::MainAlign::Center)
                .cross(CrossAlign::Center),
        ),
        Sizing::width(48.0).with_height(48.0),
    )?;
    let name = super::loc_label(&app.name, ui)
        .resolve(ui.translator())
        .into_owned();
    ui.add(
        tile,
        Icon::new(icon_by_name(&app.icon))
            .name(Label::key_with("store.aria.app-icon", &[("name", &name)])),
    )?;
    let names = ui.add_sized(head, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    ui.add(
        names,
        Text::new(app_name(store, &app.id, ui)).spec(TextSpec::title(TypeSize::S20)),
    )?;
    ui.add(
        names,
        Text::new(crate::view::rows::publisher_line(store, app)).color(ColorRole::TextMuted),
    )?;
    Ok(())
}

/// Why the last operation on this app failed; the app page and the updates page say it.
pub(super) fn failed_reason(store: &Store, id: &str) -> Option<&'static str> {
    use crate::state::OpState;
    match store.operation.as_ref().and_then(|o| o.state(id)) {
        Some(OpState::Failed) => store.last_error.as_ref().map(|e| e.message_key()),
        _ => None,
    }
}

/// After an installation that stopped for lack of free space: the way to Settings ›
/// Storage, where space is freed (`store.storage.open`). The Store itself frees nothing.
fn storage_button(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    if !store
        .last_error
        .as_ref()
        .is_some_and(|e| e.is_out_of_space())
    {
        return Ok(());
    }
    let line = ui.add(parent, Flex::row().gap(Space::S8))?;
    let open = ui.add(
        line,
        Button::new(Label::key("store.storage.open")).variant(ButtonVariant::Plain),
    )?;
    hits.bind(open, StoreAction::OpenStorage);
    Ok(())
}

/// The one main action with its progress ring (CLICKS `store.install`:
/// install → ring with percent on the button, Cancel next to it →
/// Open · Remove).
fn main_button_row(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    app: &CatalogApp,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let line = ui.add(parent, Flex::row().gap(Space::S8))?;
    let action = main_action(store, &app.id);
    let running = running_progress(store, &app.id);
    // another app's installation, update or removal runs: this page's buttons wait for it
    // (disabled), and the page says why
    let waits = store.busy()
        && running.is_none()
        && match action {
            MainAction::Install | MainAction::Update => true,
            MainAction::Open => !ultar_brand::base_apps::is_base_app(&app.id),
            _ => false,
        };
    match (action, running) {
        (MainAction::Install | MainAction::Update, Some(percent)) => {
            let cancellable = super::component::cancellable(store, &app.id);
            progress_buttons(ui, line, store, percent, cancellable, hits)
        }
        (MainAction::Install, None) => {
            install_button(ui, line, store, hits, "store.app.install", &app.id)
        }
        (MainAction::Update, None) => {
            install_button(ui, line, store, hits, "store.app.update", &app.id)
        }
        (MainAction::Open, _) => open_remove_buttons(ui, line, store, hits, &app.id),
        (MainAction::Unavailable, _) => {
            ui.add(
                line,
                Text::new(Label::key("store.app.unavailable")).color(ColorRole::TextMuted),
            )?;
            Ok(())
        }
        (MainAction::InstalledOnly, _) => Ok(()),
        (MainAction::Component | MainAction::Blocked | MainAction::NoService, _) => {
            if let Some(key) = super::component::state_key(action) {
                ui.add(line, Text::new(Label::key(key)).color(ColorRole::TextMuted))?;
            }
            Ok(())
        }
    }?;
    if waits {
        ui.add(
            parent,
            Text::new(Label::key("store.app.busy")).color(ColorRole::TextMuted),
        )?;
    }
    Ok(())
}

/// The running operation: primary button with the ring and the running part with its
/// percent as the label (without a percent the loading text stands in), Cancel next to it – as long as
/// the Store can still stop it.
fn progress_buttons(
    ui: &mut Ui,
    line: NodeId,
    store: &Store,
    percent: Option<f32>,
    cancellable: bool,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let label = match percent {
        Some(share) => super::percent_label(store, share),
        None => Label::key("store.state.loading"),
    };
    let button = ui.add_sized(
        line,
        Button::new(label).variant(ButtonVariant::Primary),
        Sizing::grow(1),
    )?;
    ui.set_loading(button, true)?;
    if !cancellable {
        return Ok(());
    }
    let cancel = ui.add(
        line,
        Button::new(Label::key("store.app.cancel")).variant(ButtonVariant::Plain),
    )?;
    hits.bind(cancel, StoreAction::Cancel);
    Ok(())
}

/// The Install/Update button before an operation runs.
fn install_button(
    ui: &mut Ui,
    line: NodeId,
    store: &Store,
    hits: &mut HitMap,
    key: &'static str,
    app: &str,
) -> Result<(), UiError> {
    let button = ui.add_sized(
        line,
        Button::new(Label::key(key)).variant(ButtonVariant::Primary),
        Sizing::grow(1),
    )?;
    let action = StoreAction::Install(app.to_string());
    super::bind_operation(ui, hits, store, button, action)
}

/// An installed, up-to-date app: Open and Remove.
fn open_remove_buttons(
    ui: &mut Ui,
    line: NodeId,
    store: &Store,
    hits: &mut HitMap,
    app: &str,
) -> Result<(), UiError> {
    let open = ui.add(
        line,
        Button::new(Label::key("store.open")).variant(ButtonVariant::Plain),
    )?;
    hits.bind(open, StoreAction::Launch(app.to_string()));
    remove_button(ui, line, store, hits, app)
}

/// Remove, for every app but the base apps of the system (they stay; updates replace them).
fn remove_button(
    ui: &mut Ui,
    line: NodeId,
    store: &Store,
    hits: &mut HitMap,
    app: &str,
) -> Result<(), UiError> {
    if ultar_brand::base_apps::is_base_app(app) {
        ui.add(
            line,
            Text::new(Label::key("store.app.system")).color(ColorRole::TextMuted),
        )?;
        return Ok(());
    }
    let remove = ui.add(
        line,
        Button::new(Label::key("store.app.remove")).variant(ButtonVariant::Danger),
    )?;
    super::bind_operation(
        ui,
        hits,
        store,
        remove,
        StoreAction::Remove(app.to_string()),
    )
}

/// Size · version · source row (board: three centred columns; unknown values
/// are the dash, as the board footnote defines).
fn stats_row(ui: &mut Ui, parent: NodeId, store: &Store, app: &CatalogApp) -> Result<(), UiError> {
    let line = ui.add(parent, Flex::row().gap(Space::S8))?;
    let size = store
        .installed_app(&app.id)
        .and_then(|i| i.size)
        .or(app.size_installed)
        // not installed and no installed size in the catalogue: what the download weighs
        // (signed catalogue), not the dash (OFFEN-PLAN 11.24 (e))
        .or(app.size_download);
    stat_cell(ui, line, "store.app.size", &size_text(size, ui))?;
    let version = store
        .installed_app(&app.id)
        .map(|i| i.version.clone())
        .or_else(|| app.version.clone())
        .unwrap_or_else(|| super::DASH.to_string());
    stat_cell(ui, line, "store.app.version", &version)?;
    stat_cell(ui, line, "store.app.source", app.source.label())?;
    Ok(())
}

fn stat_cell(ui: &mut Ui, parent: NodeId, key: &str, value: &str) -> Result<(), UiError> {
    let cell = ui.add_sized(
        parent,
        Flex::column().gap(Space::S4).cross(CrossAlign::Center),
        Sizing::grow(1),
    )?;
    ui.add(
        cell,
        Text::new(Label::key(key))
            .spec(TextSpec::new(TypeSize::S13))
            .color(ColorRole::TextMuted),
    )?;
    ui.add(cell, Text::new(Label::data(value)))?;
    Ok(())
}

/// "Permissions in plain words" card (board CompactStoreApp): each right
/// named from the app's language catalog, with its catalogue reason.
fn permissions_card(
    ui: &mut Ui,
    parent: NodeId,
    _store: &Store,
    app: &CatalogApp,
) -> Result<(), UiError> {
    let card = ui.add(parent, Card::new())?;
    ui.add(
        card,
        Text::new(Label::key("store.app.permissions")).spec(TextSpec::title(TypeSize::S17)),
    )?;
    // The board draws the rows inside the card's own list (role=list).
    let list = ui.add(card, List::new().name(Label::key("store.app.permissions")))?;
    for permission in &app.permissions {
        // Name in the first line, the plain-word reason as the sublabel
        // (the board draws exactly these two lines).
        ui.add(
            list,
            ListItem::new(permission_label(&permission.id))
                .sublabel(loc_label(&permission.reason, ui))
                .separator(),
        )?;
    }
    ui.add(
        card,
        Text::new(Label::key("store.app.permissions-hint")).color(ColorRole::TextMuted),
    )?;
    Ok(())
}

/// A permission's plain-word name: the app catalog key when present, the raw
/// id otherwise (never a failure: unknown ids are shown as data).
fn permission_label(id: &str) -> Label {
    Label::key(format!("store.perm.{id}"))
}

/// "Needs X" row (board note "Fallback browser. Needs Linux programs."):
/// each requirement opens its app page (`store.open`).
fn requires_row(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    app: &CatalogApp,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let line = ui.add(parent, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    ui.add(
        line,
        Text::new(Label::key("store.app.requires")).color(ColorRole::TextMuted),
    )?;
    for dep in &app.requires {
        if store.entry(dep).is_none() {
            // this catalogue does not offer the requirement (a runtime component only a
            // signed catalogue with its files has): said plainly, no link to an empty page
            ui.add(
                line,
                Text::new(Label::key("store.app.requires.not-offered")).color(ColorRole::TextMuted),
            )?;
            continue;
        }
        let button = ui.add(
            line,
            Button::new(app_name(store, dep, ui)).variant(ButtonVariant::Quiet),
        )?;
        hits.bind(button, StoreAction::Open(dep.clone()));
    }
    Ok(())
}

/// An installed app the catalogue no longer carries: version, Open, Remove.
fn installed_only_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    id: &str,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let back = ui.add(
        parent,
        IconButton::new(IconId::Back, Label::key("store.aria.back")),
    )?;
    hits.bind(back, StoreAction::Back);
    ui.add(
        parent,
        Text::new(app_name(store, id, ui)).spec(TextSpec::title(TypeSize::S20)),
    )?;
    let Some(entry) = store.installed_app(id) else {
        return Ok(());
    };
    ui.add(
        parent,
        Text::new(Label::key_with(
            "store.app.installed-version",
            &[("version", &entry.version)],
        ))
        .color(ColorRole::TextMuted),
    )?;
    let line = ui.add(parent, Flex::row().gap(Space::S8))?;
    let open = ui.add(
        line,
        Button::new(Label::key("store.open")).variant(ButtonVariant::Plain),
    )?;
    hits.bind(open, StoreAction::Launch(id.to_string()));
    remove_button(ui, line, store, hits, id)?;
    super::versions::card(ui, parent, store, id, hits)
}
