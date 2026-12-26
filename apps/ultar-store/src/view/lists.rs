//! The remaining areas: Categories, Search results, Installed, Updates,
//! Install-from-a-file, Offline sources, Account. The boards draw Discover,
//! the app page and the states; these follow their language: list rows,
//! badges, token spacing, every action bound.

use super::{app_name, chrome, loc_label, muted, paragraph, rows, size_text, spacer, HitMap};
use crate::action::StoreAction;
use crate::error::StoreError;
use crate::state::{Area, Store};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, EmptyState, InfoBar, Label, List, ListItem, Text, Tone,
};

pub(crate) fn categories_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    if store.catalog.data.is_none() {
        return chrome::page_title_only(ui, parent);
    }
    match store.category.as_deref() {
        None => {
            // The chooser: every category as one clickable line.
            let list = ui.add_sized(
                parent,
                List::new().name(Label::key("store.section.categories")),
                Sizing::grow(1),
            )?;
            for category in store.categories() {
                let item = ui.add(list, ListItem::new(category_label(category)).chevron())?;
                hits.bind(item, StoreAction::Category(category.to_string()));
            }
        }
        Some(category) => {
            let list = ui.add_sized(
                parent,
                List::new().name(category_label(category)),
                Sizing::grow(1),
            )?;
            let apps: Vec<_> = store
                .apps()
                .iter()
                .filter(|a| a.category == category)
                .collect();
            for app in apps {
                rows::result_row(ui, hits, list, store, app)?;
            }
        }
    }
    Ok(())
}

/// The category name if the catalog carries it, otherwise the raw id (data).
fn category_label(category: &str) -> Label {
    let key = format!("store.category.{category}");
    Label::key(key)
}

pub(crate) fn search_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let results = crate::update::visible_results(store);
    if results.is_empty() {
        return super::states::no_results_panel(ui, parent, store, hits);
    }
    let head = ui.add(parent, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    ui.add(
        head,
        Text::new(Label::key_with(
            "store.search.results",
            &[("query", &store.query)],
        ))
        .spec(TextSpec::title(TypeSize::S17)),
    )?;
    spacer(ui, head)?;
    let clear = ui.add(head, Button::new(Label::key("store.search.clear")))?;
    hits.bind(clear, StoreAction::SearchClear);
    let list = ui.add_sized(
        parent,
        List::new().name(Label::key("store.search.results")),
        Sizing::grow(1),
    )?;
    for hit in results {
        rows::result_row(ui, hits, list, store, hit.app)?;
    }
    Ok(())
}

pub(crate) fn installed_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    if store.installed.is_empty() {
        let empty = ui.add(
            parent,
            EmptyState::new(IconId::Installed, Label::key("store.installed.empty"))
                .message(Label::key("store.installed.empty-hint")),
        )?;
        let open = ui.add(
            empty,
            Button::new(Label::key("store.area.discover")).variant(ButtonVariant::Plain),
        )?;
        hits.bind(open, StoreAction::Area(Area::Discover));
        return Ok(());
    }
    let list = ui.add_sized(
        parent,
        List::new().name(Label::key("store.installed.on-device")),
        Sizing::grow(1),
    )?;
    for entry in &store.installed {
        // on a phone the button leaves little room beside it: the size goes on below
        let line = ListItem::new(app_name(store, &entry.id, ui))
            .sublabel(installed_size_label(store, &entry.id, ui))
            .icon(rows::catalog_icon(store, &entry.id))
            .whole();
        let item = ui.add(list, line)?;
        hits.bind(item, StoreAction::Open(entry.id.clone()));
        if ultar_brand::base_apps::is_base_app(&entry.id) {
            continue; // base app of the system: stays installed
        }
        let remove = ui.add(
            item,
            Button::new(Label::key("store.installed.remove")).variant(ButtonVariant::Danger),
        )?;
        super::bind_operation(
            ui,
            hits,
            store,
            remove,
            StoreAction::Remove(entry.id.clone()),
        )?;
    }
    Ok(())
}

pub(crate) fn updates_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let body = ui.add_sized(parent, Flex::column().gap(Space::S16), Sizing::grow(1))?;
    // System and app updates are separated (DESKTOP-SPEC §7.3). The system
    // row is informational: the Updater owns it.
    ui.add(
        body,
        InfoBar::new(Tone::Info, Label::key("store.updates.system"))
            .message(Label::key("store.updates.system-desc")),
    )?;
    let updates: Vec<_> = store
        .apps()
        .iter()
        .filter(|a| store.update_available(&a.id))
        .collect();
    updates_head(ui, body, store, updates.len(), hits)?;
    if updates.is_empty() {
        muted(ui, body, Label::key("store.updates.none"), TypeSize::S15)?;
        return Ok(());
    }
    // what is new, in the words of whoever published this edition (the catalogue's `[news]`)
    if let Some(news) = store.catalog.data.as_ref().and_then(|c| c.news.as_ref()) {
        ui.add(
            body,
            Text::new(Label::key("store.updates.news")).spec(TextSpec::title(TypeSize::S15)),
        )?;
        muted(ui, body, loc_label(news, ui), TypeSize::S15)?;
    }
    // what people fear about updates, answered where they decide
    let keep = Label::key("store.updates.keep-data");
    muted(ui, body, keep, TypeSize::S15)?;
    // (an update started here that failed: until 23.12.2026 only the app's own page said so)
    let failed = |a: &&crate::catalog::CatalogApp| super::app_page::failed_reason(store, &a.id);
    if let Some(reason) = updates.iter().find_map(failed) {
        let reason = paragraph(Label::key(reason), TypeSize::S15, ColorRole::Danger);
        ui.add(body, reason)?;
    }
    let list = ui.add_sized(
        body,
        List::new().name(Label::key("store.updates.apps")),
        Sizing::grow(1),
    )?;
    for app in updates {
        update_row(ui, list, store, app, hits)?;
    }
    Ok(())
}

/// Title · count · "update all" row.
fn updates_head(
    ui: &mut Ui,
    body: NodeId,
    store: &Store,
    count: usize,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let head = ui.add(body, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    ui.add(
        head,
        Text::new(Label::key("store.updates.apps")).spec(TextSpec::title(TypeSize::S17)),
    )?;
    spacer(ui, head)?;
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    ui.add(
        head,
        Text::new(Label::key_count("store.updates.available", "count", count))
            .color(ColorRole::TextMuted),
    )?;
    if count > 1 {
        let all = ui.add(head, Button::new(Label::key("store.updates.update-all")))?;
        super::bind_operation(ui, hits, store, all, StoreAction::UpdateAll)?;
    }
    Ok(())
}

/// The size line of an installed app: the size the launcher measured (program and the
/// person's data, named as such), else the signed catalogue's figure for exactly this
/// version (named as such), else the dash. A program that is part of the system is said to be
/// that, and behind it stands what the person's data in it takes.
pub(super) fn installed_size_label(store: &Store, id: &str, ui: &Ui) -> Label {
    use crate::state::InstalledSize;
    let (key, bytes) = match store.installed_size(id) {
        Some(InstalledSize::Measured(b)) => ("store.installed.size.measured", Some(b)),
        Some(InstalledSize::Catalogue(b)) => ("store.installed.size.catalog", Some(b)),
        Some(InstalledSize::InSystem(data)) => ("store.installed.size.system", data),
        None => ("store.installed.size", None),
    };
    Label::key_with(key, &[("size", &size_text(bytes, ui))])
}

/// One updatable app: version change as sublabel, Update button.
fn update_row(
    ui: &mut Ui,
    list: NodeId,
    store: &Store,
    app: &crate::catalog::CatalogApp,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let Some(installed) = store.installed_app(&app.id) else {
        return Ok(());
    };
    let item = ui.add(
        list,
        ListItem::new(loc_label(&app.name, ui))
            .sublabel(Label::key_with(
                "store.updates.version",
                &[
                    ("from", &installed.version),
                    ("to", app.version.as_deref().unwrap_or_default()),
                ],
            ))
            .icon(rows::catalog_icon(store, &app.id)),
    )?;
    hits.bind(item, StoreAction::Open(app.id.clone()));
    let btn = ui.add(
        item,
        Button::new(Label::key("store.app.update")).variant(ButtonVariant::Plain),
    )?;
    super::bind_operation(ui, hits, store, btn, StoreAction::Install(app.id.clone()))?;
    Ok(())
}

/// The name of a page on the phone; in a window it stands above the page already.
fn page_name(ui: &mut Ui, body: NodeId, key: &'static str) -> Result<(), UiError> {
    if super::is_compact(ui) {
        let name = Text::new(Label::key(key));
        ui.add(body, name.spec(TextSpec::title(TypeSize::S17)))?;
    }
    Ok(())
}

pub(crate) fn install_file_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let body = ui.add_sized(parent, Flex::column().gap(Space::S12), Sizing::grow(1))?;
    page_name(ui, body, "store.file.title")?;
    muted(ui, body, Label::key("store.file.desc"), TypeSize::S15)?;
    let files = match store.catalog.dir.as_deref() {
        Some(dir) => crate::source::package_files(std::path::Path::new(dir)),
        None => Vec::new(),
    };
    if files.is_empty() {
        muted(ui, body, Label::key("store.file.empty"), TypeSize::S15)?;
        return Ok(());
    }
    let list = ui.add_sized(
        body,
        List::new().name(Label::key("store.file.pick")),
        Sizing::grow(1),
    )?;
    for file in files {
        let item = ui.add(
            list,
            ListItem::new(Label::data(&file)).icon(IconId::PackageFile),
        )?;
        let install = ui.add(
            item,
            Button::new(Label::key("store.app.install")).variant(ButtonVariant::Plain),
        )?;
        let dir = store.catalog.dir.clone().unwrap_or_default();
        let action = StoreAction::InstallFile(format!("{dir}/{file}"));
        super::bind_operation(ui, hits, store, install, action)?;
    }
    Ok(())
}

pub(crate) fn offline_sources_page(
    ui: &mut Ui,
    parent: NodeId,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), UiError> {
    let body = ui.add_sized(parent, Flex::column().gap(Space::S12), Sizing::grow(1))?;
    page_name(ui, body, "store.offline.title")?;
    muted(ui, body, Label::key("store.offline.desc"), TypeSize::S15)?;
    if store.catalog.sources.is_empty() {
        muted(ui, body, Label::key("store.offline.none"), TypeSize::S15)?;
        return Ok(());
    }
    let list = ui.add_sized(
        body,
        List::new().name(Label::key("store.offline.title")),
        Sizing::grow(1),
    )?;
    for source in &store.catalog.sources {
        let refused = source
            .refused
            .clone()
            .map(|e| StoreError::Source(e).message_key());
        let reason = refused.map(|key| Label::key(key).resolve(ui.translator()).into_owned());
        let said = match &reason {
            Some(reason) => Label::key_with("store.offline.sign-bad", &[("reason", reason)]),
            None => Label::key("store.offline.sign-ok"),
        };
        let name = Label::data(&source.drive.called(ui.translator()));
        let icon = match source.drive.kind {
            "disk" => IconId::Disk,
            _ => IconId::Usb,
        };
        let item = ui.add(list, ListItem::new(name).sublabel(said).icon(icon))?;
        if source.has_catalog {
            let use_btn = ui.add(
                item,
                Button::new(Label::key("store.offline.use")).variant(ButtonVariant::Plain),
            )?;
            hits.bind(
                use_btn,
                StoreAction::UseSource(source.dir.display().to_string()),
            );
        }
    }
    Ok(())
}

pub(crate) fn account_page(
    ui: &mut Ui,
    parent: NodeId,
    _store: &Store,
    _hits: &mut HitMap,
) -> Result<(), UiError> {
    // Informational by design: signing in and the account services are owned
    // by Settings (DESKTOP-SPEC §10); the store adds no duplicate controls.
    let body = ui.add_sized(parent, Flex::column().gap(Space::S12), Sizing::grow(1))?;
    page_name(ui, body, "store.account.title")?;
    muted(ui, body, Label::key("store.account.desc"), TypeSize::S15)?;
    muted(
        ui,
        body,
        Label::key("store.account.sign-in-note"),
        TypeSize::S15,
    )?;
    Ok(())
}
