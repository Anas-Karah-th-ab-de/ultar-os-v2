//! Repeated pieces: the desktop card of one app, the compact row, the
//! publisher line and the status badge (boards Store / CompactStore).

use super::{
    app_name, app_sign, icon_by_name, loc_label, resolved_name, size_text, summary, HitMap,
};
use crate::action::StoreAction;
use crate::catalog::CatalogApp;
use crate::state::Store;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, Label, ListItem, Text, Tone};

/// The status pill of an app (board: green check `Installed`, grey `Not
/// installed`; an available update the accent pill; chosen at the installation and not
/// installed yet the accent pill `Chosen` – or, without a package in this source, that there is
/// none).
pub(crate) fn badge_for(store: &Store, id: &str) -> Badge {
    if let Some(running) = running_badge(store, id) {
        return running;
    }
    if store.is_installed(id) {
        if store.update_available(id) {
            Badge::new(Label::key("store.badge.update")).tone(Tone::Accent)
        } else {
            Badge::new(Label::key("store.badge.installed"))
                .tone(Tone::Success)
                .with_icon()
        }
    } else if store.is_chosen_missing(id) {
        Badge::new(Label::key("store.badge.chosen")).tone(Tone::Accent)
    } else if store.is_chosen_absent(id) {
        Badge::new(Label::key("store.badge.no-package")).tone(Tone::Neutral)
    } else {
        Badge::new(Label::key("store.badge.not-installed")).tone(Tone::Neutral)
    }
}

/// While this app is installed or updated its pill names the running part with its percent
/// ([`super::percent_label`]) – or, without
/// a number (no signed size, or the system's part of the work), that it is in progress.
fn running_badge(store: &Store, id: &str) -> Option<Badge> {
    let op = store.operation.as_ref()?;
    if op.kind == crate::state::OpKind::Remove {
        return None;
    }
    let label = match super::running_progress(store, id)? {
        Some(share) => super::percent_label(store, share),
        None => Label::key("store.badge.running"),
    };
    Some(Badge::new(label).tone(Tone::Accent))
}

/// The publisher line `{publisher} · verified`: the signature of the
/// catalogue attests its publisher rows (offline first: an unverifiable
/// catalogue never loads — [`crate::source`]).
///
/// A program from another system names that system too (`{publisher} · Linux · verified`,
/// docs/archiv/FREMD-APPS.md: the source mark), so it is never mistaken for an Ultar app.
pub(crate) fn publisher_line(store: &Store, app: &CatalogApp) -> Label {
    let foreign = app.source != crate::catalog::Source::Ultar;
    let key = match (store.catalog.verified, foreign) {
        (true, false) => "store.publisher.verified",
        (false, false) => "store.publisher.unverified",
        (true, true) => "store.publisher.verified_from",
        (false, true) => "store.publisher.unverified_from",
    };
    Label::key_with(
        key,
        &[
            ("publisher", app.publisher.as_str()),
            ("source", app.source.label()),
        ],
    )
}

/// The desktop card (board Store). Cards never install directly: the header
/// opens the app page (`store.open`); installed apps get an Open button.
pub(crate) fn card_of(
    ui: &mut Ui,
    hits: &mut HitMap,
    parent: NodeId,
    store: &Store,
    app: &CatalogApp,
) -> Result<(), UiError> {
    // Board Store card: radius 12 (card), padding 12, gap 8, surface fill.
    let body = ui.add_sized(
        parent,
        ultar_ui::widgets::Card::new().flex(
            Flex::column()
                .gap(Space::S8)
                .padding(Padding::all(Space::S12)),
        ),
        Sizing::grow(1),
    )?;
    // Header: icon + name + publisher as one clickable row (the board wraps
    // all three in the `store.open` button).
    let header = ui.add(
        body,
        ListItem::new(app_name(store, &app.id, ui))
            .sublabel(publisher_line(store, app))
            .app(app_sign(app)),
    )?;
    hits.bind(header, StoreAction::Open(app.id.clone()));
    let details = Label::key_with("store.aria.details", &[("name", &resolved(&app.name, ui))]);
    ui.set_accessible_name(header, Some(details))?;
    // it takes what the tallest card of the row leaves: the footers stand in one line
    let text = ui.add_sized(body, Flex::column(), Sizing::grow(1))?;
    summary(ui, text, loc_label(&app.summary, ui))?;
    // Footer: badge, size (from the catalogue, `—` = it names none), Open / Update.
    let footer = ui.add(body, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    ui.add(footer, badge_for(store, &app.id))?;
    let button = footer_button(store, app);
    if button.is_none() && !store.is_installed(&app.id) && !store.is_chosen_absent(&app.id) {
        // what it takes stands where the person decides; beside a button there is no room
        let size = size_text(app.size_installed.or(app.size_download), ui);
        let size = Text::new(Label::data(&size));
        ui.add(footer, size.color(ColorRole::TextMuted))?;
    }
    ui.add_sized(footer, Flex::row(), Sizing::grow(1))?;
    if let Some(button) = button {
        let node = ui.add(footer, button)?;
        super::bind_operation(ui, hits, store, node, footer_action(store, &app.id))?;
        let aria = match footer_action(store, &app.id) {
            StoreAction::Launch(_) => "store.aria.open",
            StoreAction::Open(_) => "store.aria.details",
            _ => return Ok(()),
        };
        let aria = Label::key_with(aria, &[("name", &resolved(&app.name, ui))]);
        ui.set_accessible_name(node, Some(aria))?;
    }
    Ok(())
}

fn resolved(loc: &crate::catalog::Loc, ui: &Ui) -> String {
    loc.text(ui.env().lang).to_string()
}

fn footer_button(store: &Store, app: &CatalogApp) -> Option<Button> {
    if store.update_available(&app.id) {
        Some(Button::new(Label::key("store.app.update")))
    } else if store.is_installed(&app.id) && !store.is_component(&app.id) {
        // a runtime component is nothing to open: its status pill says "Installed"
        Some(Button::new(Label::key("store.open")))
    } else if store.is_chosen_missing(&app.id) {
        // the hint above asks for it: the button leads to its page, where it is installed
        Some(Button::new(Label::key("store.card.install")))
    } else {
        None // cards never install directly (CLICKS store.open note)
    }
}

fn footer_action(store: &Store, id: &str) -> StoreAction {
    let id = id.to_string();
    if store.update_available(&id) {
        StoreAction::Install(id)
    } else if store.is_installed(&id) {
        StoreAction::Launch(id)
    } else {
        StoreAction::Open(id)
    }
}

/// The compact row (board CompactStore): the whole line opens the app page;
/// trailing status pill; the chevron marks that it opens a page.
pub(crate) fn compact_row(
    ui: &mut Ui,
    hits: &mut HitMap,
    list: NodeId,
    store: &Store,
    app: &CatalogApp,
) -> Result<(), UiError> {
    let item = ui.add(
        list,
        ListItem::new(app_name(store, &app.id, ui))
            .sublabel(publisher_line(store, app))
            .app(app_sign(app))
            .chevron(),
    )?;
    hits.bind(item, StoreAction::Open(app.id.clone()));
    ui.add(item, badge_for(store, &app.id))?;
    let details = Label::key_with("store.aria.details", &[("name", &resolved(&app.name, ui))]);
    ui.set_accessible_name(item, Some(details))?;
    Ok(())
}

/// The installed-app row with a trailing Open button (`store.launch`; boards
/// SurfaceStates offline/error panels and the Installed page).
pub(crate) fn launch_row(
    ui: &mut Ui,
    hits: &mut HitMap,
    list: NodeId,
    store: &Store,
    id: &str,
) -> Result<(), UiError> {
    let item = ui.add(
        list,
        ListItem::new(app_name(store, id, ui)).icon(catalog_icon(store, id)),
    )?;
    let open = ui.add(
        item,
        Button::new(Label::key("store.open")).variant(ButtonVariant::Quiet),
    )?;
    hits.bind(open, StoreAction::Launch(id.to_string()));
    let aria = Label::key_with(
        "store.aria.open",
        &[("name", &resolved_name(store, id, ui))],
    );
    ui.set_accessible_name(open, Some(aria))?;
    Ok(())
}

/// A search/category result row: opens the app page; the trailing control
/// reflects the app state (Open / Update / status pill).
pub(crate) fn result_row(
    ui: &mut Ui,
    hits: &mut HitMap,
    list: NodeId,
    store: &Store,
    app: &CatalogApp,
) -> Result<(), UiError> {
    let item = ui.add(
        list,
        ListItem::new(app_name(store, &app.id, ui))
            .sublabel(loc_label(&app.summary, ui))
            .app(app_sign(app)),
    )?;
    hits.bind(item, StoreAction::Open(app.id.clone()));
    match footer_button(store, app) {
        Some(button) => {
            let node = ui.add(item, button)?;
            super::bind_operation(ui, hits, store, node, footer_action(store, &app.id))?;
        }
        None => {
            ui.add(item, badge_for(store, &app.id))?;
        }
    }
    Ok(())
}

/// The sign of an app in a list: the catalogue's; for one it does not carry the app's own in the
/// family of the system's apps.
pub(crate) fn catalog_icon(store: &Store, id: &str) -> IconId {
    let listed = store.entry(id).map(|a| icon_by_name(&a.icon));
    let own = || ultar_ui::icon::family::app_symbol(id).map(|(_, sign)| sign);
    listed.or_else(own).unwrap_or(IconId::Package)
}

#[cfg(test)]
mod source_mark {
    use super::publisher_line;
    use crate::action::StoreEvent;
    use crate::catalog::Catalog;
    use crate::source::LoadedCatalog;
    use crate::Store;
    use ultar_ui::widgets::Label;

    fn store(verified: bool) -> Store {
        let mut s = Store::new();
        let _ = s.event(StoreEvent::CatalogLoaded(Ok(LoadedCatalog {
            catalog: Catalog::parse(crate::SAMPLE_CATALOG).unwrap(),
            verified,
            signer: Some("test".into()),
            dir: None,
        })));
        s
    }

    fn key(label: &Label) -> String {
        format!("{label:?}")
    }

    #[test]
    fn programs_from_other_systems_name_their_system() {
        for verified in [true, false] {
            let s = store(verified);
            let firefox = s.entry("firefox").unwrap();
            let line = key(&publisher_line(&s, firefox));
            assert!(line.contains("_from"), "{line}");
            assert!(line.contains("Linux"), "{line}");
            let office = s.entry("km-office").unwrap();
            let line = key(&publisher_line(&s, office));
            assert!(
                !line.contains("_from"),
                "an Ultar app has no source mark: {line}"
            );
        }
    }
}
