//! Everything that opens above the window: the page panel of the tracking-protection
//! button (`browser.shield`), the download list (`browser.downloads`), the browser menu,
//! the settings and the permission prompt of a site. Each is built when it opens and
//! removed when it closes.

use super::protection::add_switch;
use crate::engine::{DownloadId, Filter, PermissionKind};
use crate::model::downloads::{Download, State};
use crate::model::permissions::Decision;
use crate::model::settings::Settings;
use crate::url::SearchEngine;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Dialog, EmptyState, Label, Menu, MenuItem, Row, Scroll, Select,
    Switch, Text,
};

/// Menu item: new tab.
pub const MENU_NEW_TAB: u32 = 1;
/// Menu item: new private tab.
pub const MENU_PRIVATE: u32 = 2;
/// Menu item: downloads.
pub const MENU_DOWNLOADS: u32 = 3;
/// Menu item: the page panel.
pub const MENU_SITE: u32 = 4;
/// Menu item: settings.
pub const MENU_SETTINGS: u32 = 5;
/// Menu item: the password vault.
pub const MENU_PASSWORDS: u32 = 6;
/// Menu item: the page smaller (`browser.zoom`).
pub const MENU_ZOOM_OUT: u32 = 7;
/// Menu item: the page as it is made, 100 % (`browser.zoom`).
pub const MENU_ZOOM_RESET: u32 = 8;
/// Menu item: the page larger (`browser.zoom`).
pub const MENU_ZOOM_IN: u32 = 9;

/// Menu item: the pages visited last (a submenu).
pub const MENU_HISTORY: u32 = 11;
/// Menu item: the bookmarks (a submenu).
pub const MENU_BOOKMARKS: u32 = 12;
/// Menu item: clear the history.
pub const MENU_HISTORY_CLEAR: u32 = 13;
/// Menu item: keep the shown page, or stop keeping it.
pub const MENU_BOOKMARK: u32 = 14;
/// Menu item: the whole history in the library.
pub const MENU_ALL_HISTORY: u32 = 15;
/// Menu item: every bookmark in the library.
pub const MENU_ALL_BOOKMARKS: u32 = 16;

/// Menu item: forward (`browser.forward`), where the toolbar has no room for its button.
pub const MENU_FORWARD: u32 = 17;
/// Menu item: reload, or stop while the page loads (`browser.reload`), there as well.
pub const MENU_RELOAD: u32 = 18;

/// The commands a compact window has in its menu instead of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moves {
    /// History ahead.
    pub forward: bool,
    /// There is something to load again.
    pub reload: bool,
    /// The page loads: the command stops it.
    pub loading: bool,
}

/// The submenus of the browser menu that list pages.
pub struct Places {
    /// The pages visited last.
    pub history: Menu,
    /// The bookmarks.
    pub bookmarks: Menu,
}

/// "Forward" and "Reload" as the first rows of a menu.
fn move_rows(tr: &Translator, moves: Moves) -> Vec<MenuItem> {
    let mut forward = MenuItem::new(MENU_FORWARD, Label::key("web.forward")).icon(IconId::Forward);
    if !moves.forward {
        forward = forward.disabled();
    }
    let (key, icon, shortcut) = match moves.loading {
        true => ("web.stop", IconId::Close, "Esc"),
        false => ("web.reload", IconId::Reload, "F5"),
    };
    let reload = MenuItem::new(MENU_RELOAD, Label::key(key)).icon(icon);
    let mut reload = reload.shortcut(Label::shortcut(tr, shortcut));
    if !moves.reload {
        reload = reload.disabled();
    }
    vec![forward, reload]
}

/// The browser menu (keyboard: Menu key, Alt+F or F10; pointer: secondary click on the
/// tab strip or the toolbar); `moves`: what the toolbar of a compact window has no room for.
pub fn menu(
    tr: &Translator,
    on_page: bool,
    zoom: u16,
    places: Places,
    moves: Option<Moves>,
) -> Menu {
    let mut site = MenuItem::new(MENU_SITE, Label::key("web.menu.site")).icon(IconId::Shield);
    if !on_page {
        site = site.disabled();
    }
    let mut new_tab = MenuItem::new(MENU_NEW_TAB, Label::key("web.menu.newtab")).icon(IconId::Plus);
    if moves.is_some() {
        new_tab = new_tab.separated();
    }
    let mut items = moves.map_or_else(Vec::new, |moves| move_rows(tr, moves));
    items.extend([
        new_tab,
        MenuItem::new(MENU_PRIVATE, Label::key("web.menu.private")).icon(IconId::Eye),
        MenuItem::new(MENU_HISTORY, Label::key("web.menu.history"))
            .icon(IconId::Clock)
            .submenu(places.history)
            .separated(),
        MenuItem::new(MENU_BOOKMARKS, Label::key("web.menu.bookmarks"))
            .icon(IconId::PlaceDocuments)
            .submenu(places.bookmarks),
        MenuItem::new(MENU_DOWNLOADS, Label::key("web.menu.downloads"))
            .icon(IconId::Download)
            .shortcut(Label::shortcut(tr, "Ctrl+J")),
        zoom_row(on_page, zoom).separated(),
        site.separated(),
        MenuItem::new(MENU_PASSWORDS, Label::key("web.menu.passwords")).icon(IconId::Lock),
        MenuItem::new(MENU_SETTINGS, Label::key("web.menu.settings")).icon(IconId::Gear),
    ]);
    Menu::new(items)
}

/// Menu item: the zoom row "Zoom  [−] 100 % [+]" (board BrowserMenu; `browser.zoom`). The
/// row itself is chosen by none of its buttons; the buttons are [`MENU_ZOOM_OUT`],
/// [`MENU_ZOOM_RESET`] and [`MENU_ZOOM_IN`].
pub const MENU_ZOOM: u32 = 10;

/// The zoom row of the browser menu (board BrowserMenu): smaller, the zoom now (back to
/// 100 % when chosen), larger – one row instead of three items. The zoom acts on a page; on
/// the start page, drawn by the window itself, the row is greyed out.
fn zoom_row(on_page: bool, zoom: u16) -> MenuItem {
    let percent = zoom.to_string();
    let mut smaller =
        MenuItem::new(MENU_ZOOM_OUT, Label::key("web.menu.zoom_out")).sign(Label::data("\u{2212}"));
    let mut larger =
        MenuItem::new(MENU_ZOOM_IN, Label::key("web.menu.zoom_in")).sign(Label::data("+"));
    let now = Label::key_with("web.menu.zoom_percent", &[("percent", &percent)]);
    let reset = Label::key_with("web.menu.zoom_reset", &[("percent", &percent)]);
    let reset = MenuItem::new(MENU_ZOOM_RESET, reset).sign(now);
    if zoom <= crate::ipc::ZOOM_MIN {
        smaller = smaller.disabled();
    }
    if zoom >= crate::ipc::ZOOM_MAX {
        larger = larger.disabled();
    }
    let row =
        MenuItem::new(MENU_ZOOM, Label::key("web.menu.zoom")).row(vec![smaller, reset, larger]);
    if on_page {
        row
    } else {
        row.disabled()
    }
}

/// What the page panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShieldView {
    /// Host of the page.
    pub host: String,
    /// Blocked on this page (`None`: the engine does not count, or nothing of it could reach the
    /// internet anyway: a page of the home network).
    pub blocked: Option<u32>,
    /// Whether the engine blocks ads and trackers at all.
    pub filter: Filter,
    /// Protection for this site.
    pub site_on: bool,
    /// Encrypted connection to a site whose name was checked.
    pub secure: bool,
    /// An `https` address: without `secure` one of the home network whose certificate nobody
    /// vouches for (no other is opened).
    pub tls: bool,
    /// A page of the home network: whether it is opened without a question.
    pub home: Option<bool>,
    /// The site's rights.
    pub rights: Vec<(PermissionKind, Decision)>,
}

/// The nodes of the page panel.
#[derive(Debug, Clone)]
pub struct ShieldPanel {
    /// The panel.
    pub dialog: NodeId,
    /// "Protection for this site".
    pub site: NodeId,
    /// "Open without asking", for a page of the home network (`browser.local.keep`).
    pub home: Option<NodeId>,
    /// One choice per right.
    pub rights: Vec<(NodeId, PermissionKind)>,
    /// Close.
    pub close: NodeId,
}

/// A small line below something; a sentence takes as many lines as it needs.
pub(super) fn small(label: Label) -> Text {
    Text::new(label)
        .spec(TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap))
        .color(ColorRole::TextMuted)
}

pub(super) fn panel(ui: &mut Ui, title: Label) -> Result<NodeId, UiError> {
    let root = ui.root();
    ui.add_sized(
        root,
        Dialog::panel(title),
        Sizing::width(10.0 * Space::S32.points()),
    )
}

/// The size of what scrolls in a sheet: all that is left of one that is as high as the window. In a
/// compact window a sheet lies at the bottom, as high as its content: there it is that high, too,
/// and gives way when the window is lower.
pub(super) fn sheet_rows(ui: &Ui) -> Sizing {
    match super::bars::compact(ui) {
        true => Sizing::AUTO,
        false => Sizing::grow(1),
    }
}

/// The part `scroll` of an open sheet after the window got another width.
pub(super) fn fit_sheet(ui: &mut Ui, scroll: NodeId) -> Result<(), UiError> {
    ui.set_sizing(scroll, sheet_rows(ui))
}

/// Opens the page panel at the tracking-protection button. In a window too low for all of it the
/// rows scroll; what the connection is worth and "Close" stay whole below them.
pub fn open_shield(ui: &mut Ui, anchor: NodeId, view: &ShieldView) -> Result<ShieldPanel, UiError> {
    let dialog = panel(ui, Label::key("web.panel.title"))?;
    ui.add(dialog, Text::new(Label::data(&view.host)))?;
    if let Some(blocked) = view.blocked.filter(|_| view.filter == Filter::Active) {
        let count = blocked.to_string();
        ui.add(
            dialog,
            small(Label::key_with("web.panel.blocked", &[("count", &count)])),
        )?;
    }
    let rows = Scroll::new().flex(Flex::column().gap(Space::S12));
    let rows = ui.add(dialog, rows.name(Label::key("web.panel.title")))?;
    let site = add_switch(ui, rows, "web.panel.site", view.site_on, view.filter)?;
    let home = match view.home {
        Some(kept) => {
            let name = || Label::key("web.panel.home");
            let row = ui.add(rows, Row::new(name()))?;
            Some(ui.add(row, Switch::new(name(), kept))?)
        }
        None => None,
    };
    let rights = add_rights(ui, rows, &view.rights)?;
    add_connection(ui, dialog, view)?;
    let mut close = Button::new(Label::key("web.panel.close"));
    close.variant = ButtonVariant::Quiet;
    let close = ui.add(dialog, close)?;
    ui.set_cancel_action(dialog, Some(close))?;
    ui.open_panel(dialog, anchor)?;
    Ok(ShieldPanel {
        dialog,
        site,
        home,
        rights,
        close,
    })
}

/// A row with a choice for each right of the site.
fn add_rights(
    ui: &mut Ui,
    rows: NodeId,
    listed: &[(PermissionKind, Decision)],
) -> Result<Vec<(NodeId, PermissionKind)>, UiError> {
    let mut rights = Vec::new();
    let options: Vec<Label> = Decision::ALL.iter().map(|d| Label::key(d.key())).collect();
    for (kind, decision) in listed {
        let row = ui.add(rows, Row::new(Label::key(kind.key())))?;
        let index = Decision::ALL
            .iter()
            .position(|d| d == decision)
            .unwrap_or(0);
        let select = Select::new(Label::key(kind.key()), options.clone()).selected(index);
        rights.push((ui.add(row, select)?, *kind));
    }
    Ok(rights)
}

/// What the connection to the site is worth.
fn add_connection(ui: &mut Ui, dialog: NodeId, view: &ShieldView) -> Result<(), UiError> {
    let state = match (view.secure, view.tls) {
        (true, _) => "web.panel.secure",
        (false, true) => "web.panel.unverified",
        (false, false) => "web.panel.insecure",
    };
    let line = ui.add(dialog, Flex::row().cross(CrossAlign::Center).gap(Space::S4))?;
    let icon = if view.secure {
        IconId::Secure
    } else {
        IconId::Warning
    };
    ui.add(line, ultar_ui::widgets::Icon::new(icon).small())?;
    ui.add(line, small(Label::key(state)))?;
    Ok(())
}

/// The nodes of the download list.
#[derive(Debug, Clone)]
pub struct DownloadsPanel {
    /// The panel.
    pub dialog: NodeId,
    /// Open buttons.
    pub open: Vec<(NodeId, DownloadId)>,
    /// Show-in-folder buttons.
    pub show: Vec<(NodeId, DownloadId)>,
    /// Cancel buttons (running downloads).
    pub cancel: Vec<(NodeId, DownloadId)>,
    /// Clear.
    pub clear: Option<NodeId>,
}

fn status(d: &Download) -> Label {
    match d.state {
        State::Running { .. } => {
            let percent = d
                .share()
                .map_or_else(|| "…".to_string(), |s| format!("{:.0}%", s * 100.0));
            Label::key_with("web.dl.running", &[("percent", &percent)])
        }
        State::Done => Label::key("web.dl.done"),
        State::Failed => Label::key("web.dl.failed"),
        State::Cancelled => Label::key("web.dl.cancelled"),
    }
}

pub(super) fn quiet(label: &str) -> Button {
    let mut b = Button::new(Label::key(label));
    b.variant = ButtonVariant::Quiet;
    b
}

/// Opens the download list at the downloads button.
pub fn open_downloads(
    ui: &mut Ui,
    anchor: NodeId,
    list: &[Download],
) -> Result<DownloadsPanel, UiError> {
    let dialog = panel(ui, Label::key("web.dl.title"))?;
    let mut p = DownloadsPanel {
        dialog,
        open: Vec::new(),
        show: Vec::new(),
        cancel: Vec::new(),
        clear: None,
    };
    if list.is_empty() {
        ui.add(
            dialog,
            EmptyState::new(IconId::Download, Label::key("web.dl.empty")),
        )?;
    }
    for d in list.iter().rev() {
        let item = ui.add(dialog, Flex::column().gap(Space::S4))?;
        ui.add(item, Text::new(Label::name(&d.name)))?;
        ui.add(item, small(status(d)))?;
        let buttons = ui.add(item, Flex::row().gap(Space::S8).wrap())?;
        match d.state {
            State::Running { .. } => p
                .cancel
                .push((ui.add(buttons, quiet("web.dl.cancel"))?, d.id)),
            State::Done => {
                p.open.push((ui.add(buttons, quiet("web.dl.open"))?, d.id));
                p.show.push((ui.add(buttons, quiet("web.dl.show"))?, d.id));
            }
            State::Failed | State::Cancelled => {}
        }
    }
    if list
        .iter()
        .any(|d| !matches!(d.state, State::Running { .. }))
    {
        p.clear = Some(ui.add(dialog, Button::new(Label::key("web.dl.clear")))?);
    }
    ui.open_panel(dialog, anchor)?;
    Ok(p)
}

/// The nodes of the settings dialog.
#[derive(Debug, Clone)]
pub struct SettingsDialog {
    /// The dialog.
    pub dialog: NodeId,
    /// Search engine choice.
    pub search: NodeId,
    /// Protection switch.
    pub protection: NodeId,
    /// Tor switch (applies from the next start).
    pub tor: NodeId,
    /// Clear history.
    pub clear: NodeId,
    /// Close.
    pub close: NodeId,
}

/// Opens the settings; `filter`: whether the engine blocks ads and trackers at all.
pub fn open_settings(
    ui: &mut Ui,
    settings: &Settings,
    filter: Filter,
) -> Result<SettingsDialog, UiError> {
    let root = ui.root();
    let dialog = ui.add(root, Dialog::new(Label::key("web.settings.title")))?;
    let names: Vec<Label> = SearchEngine::ALL
        .iter()
        .map(|e| Label::data(e.name()))
        .collect();
    let index = SearchEngine::ALL
        .iter()
        .position(|e| *e == settings.search)
        .unwrap_or(0);
    let card = ui.add(dialog, Card::new().flex(Flex::column()))?;
    let row = ui.add(card, Row::new(Label::key("web.settings.search")))?;
    let search = ui.add(
        row,
        Select::new(Label::key("web.settings.search"), names).selected(index),
    )?;
    let key = "web.settings.protection";
    let protection = add_switch(ui, card, key, settings.protection, filter)?;
    let tor = Row::new(Label::key("web.settings.tor")).last();
    let row = ui.add(card, tor)?;
    let tor = ui.add(
        row,
        Switch::new(Label::key("web.settings.tor"), settings.tor),
    )?;
    let end = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
    let buttons = ui.add(dialog, end)?;
    let clear = ui.add(buttons, Button::new(Label::key("web.settings.clear")))?;
    let mut close = Button::new(Label::key("web.settings.close"));
    close.variant = ButtonVariant::Primary;
    let close = ui.add(buttons, close)?;
    ui.set_cancel_action(dialog, Some(close))?;
    ui.set_default_action(dialog, Some(close))?;
    ui.open_dialog(dialog)?;
    Ok(SettingsDialog {
        dialog,
        search,
        protection,
        tor,
        clear,
        close,
    })
}

/// Closes and removes a panel or dialog.
pub fn close(ui: &mut Ui, dialog: NodeId) {
    let _ = ui.close_dialog(dialog);
    let _ = ui.remove(dialog);
}
