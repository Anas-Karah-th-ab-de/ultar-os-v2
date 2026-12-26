//! The screens (APP-RULES §2 `view/`): every page and every state, built with
//! `ultar-ui` widgets only. No colour, size or radius is written here: every
//! value is a token; every visible text is a catalog key (`Label::key`) or
//! catalogue data (`Label::data`).
//!
//! The window width chooses the layout: the wide layout is the board "Store",
//! the compact one the boards "CompactStore"/"CompactStoreApp" (tokens
//! `layout.compact_max`). The shared page states come from "SurfaceStates".
//!
//! [`build`] rebuilds the whole tree for the current [`Store`] and fills a
//! [`HitMap`]: every clickable node is bound to exactly one [`StoreAction`],
//! so there are no dead clicks, and the click tests iterate the map to prove
//! every `store.*` action of docs/referenz/CLICKS.md does what it says.

use crate::action::StoreAction;
use crate::catalog::Loc;
use crate::state::{OpState, Store};
use std::collections::BTreeMap;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Rebuild, Ui, UiError};
use ultar_ui::widgets::{Label, Menu, MenuItem, Text, Widget};

mod app_page;
mod chrome;
mod component;
mod discover;
mod lists;
mod rows;
mod states;
mod versions;

/// The desktop nav column width (board Store: 240).
pub(crate) const NAV_WIDTH: f32 = 240.0;

/// Which action each clickable node performs (rebuilt every frame).
#[derive(Default)]
pub struct HitMap {
    hits: BTreeMap<NodeId, StoreAction>,
    search: Option<NodeId>,
    tabs: Vec<(NodeId, Vec<crate::state::Area>)>,
    menus: Vec<(NodeId, Vec<crate::state::Area>)>,
}

impl HitMap {
    /// The search field node (its text is read after `TextChanged`).
    pub fn search_field(&self) -> Option<NodeId> {
        self.search
    }

    /// The tab strip node of the phone layout (click tests drive it).
    pub fn tab_bar(&self) -> Option<NodeId> {
        self.tabs.first().map(|(n, _)| *n)
    }

    /// The action bound to this node, if it is clickable.
    pub fn action_of(&self, node: NodeId) -> Option<&StoreAction> {
        self.hits.get(&node)
    }

    /// Every distinct action id reachable on the current screen.
    pub fn ids(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = self.hits.values().map(StoreAction::id).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The first node bound to an equal action (click tests locate it).
    pub fn node_for(&self, action: &StoreAction) -> Option<NodeId> {
        self.hits
            .iter()
            .find(|(_, a)| *a == action)
            .map(|(n, _)| *n)
    }

    /// All nodes bound to actions with this board id, in map order.
    pub fn nodes_for_id(&self, id: &str) -> Vec<NodeId> {
        self.hits
            .iter()
            .filter(|(_, a)| a.id() == id)
            .map(|(n, _)| *n)
            .collect()
    }

    pub(crate) fn bind(&mut self, node: NodeId, action: StoreAction) {
        self.hits.insert(node, action);
    }

    pub(crate) fn set_search(&mut self, node: NodeId) {
        self.search = Some(node);
    }

    pub(crate) fn set_tabs(&mut self, node: NodeId, areas: Vec<crate::state::Area>) {
        self.tabs.push((node, areas));
    }

    pub(crate) fn set_menu(&mut self, owner: NodeId, areas: Vec<crate::state::Area>) {
        self.menus.push((owner, areas));
    }

    /// Translates one emitted toolkit action into a `StoreAction`.
    pub fn translate(&self, ui: &Ui, action: &Action) -> Option<StoreAction> {
        match &action.kind {
            ActionKind::TextChanged if self.search == Some(action.node) => {
                Some(StoreAction::Search(ui_text(ui, action.node)))
            }
            ActionKind::Selected(index) => {
                if let Some((_, areas)) = self.tabs.iter().find(|(n, _)| *n == action.node) {
                    return areas.get(*index).copied().map(StoreAction::Area);
                }
                self.action_of(action.node).cloned()
            }
            ActionKind::MenuChosen(id) => {
                let index = usize::try_from(*id).ok().and_then(|i| i.checked_sub(1));
                let areas = self.menus.first().map(|(_, a)| a);
                match (areas, index) {
                    (Some(areas), Some(i)) => areas.get(i).copied().map(StoreAction::Area),
                    _ => None,
                }
            }
            _ => self.action_of(action.node).cloned(),
        }
    }

    /// Opens the `store.more` menu of an owner node (after a `StoreAction::More`).
    pub fn open_more(&self, ui: &mut Ui, owner: NodeId) -> Result<(), UiError> {
        let areas = self
            .menus
            .iter()
            .find(|(n, _)| *n == owner)
            .map(|(_, a)| a.clone());
        match areas {
            Some(areas) => {
                let items: Vec<MenuItem> = areas
                    .iter()
                    .enumerate()
                    .map(|(i, area)| {
                        MenuItem::new(
                            u32::try_from(i + 1).unwrap_or(u32::MAX),
                            Label::key(chrome::area_key(*area)),
                        )
                        .icon(chrome::area_icon(*area))
                    })
                    .collect();
                ui.open_menu(owner, Menu::new(items))
            }
            None => Ok(()),
        }
    }
}

/// The page in the window: what its places do, and whether the store has moved on since.
#[derive(Default)]
pub struct Page {
    /// What each place does.
    pub hits: HitMap,
    late: Rebuild,
}

impl Page {
    /// The store changed: the page is out of date.
    pub fn outdated(&mut self) {
        self.late.want();
    }

    /// Builds the page anew when it is out of date – the percent of a download does that many
    /// times a second, so never while something is held or the menu is open. That clears the
    /// input state; the caret stays in the search field while the user types (it restarts at the
    /// end).
    pub fn show(&mut self, ui: &mut Ui, store: &Store) -> Result<(), UiError> {
        if !self.late.take(ui) {
            return Ok(());
        }
        let field = self.hits.search_field();
        let had_focus = field.is_some_and(|field| ui.focused() == Some(field));
        build(ui, store, &mut self.hits)?;
        if let Some(field) = self.hits.search_field().filter(|_| had_focus) {
            let _ = ui.focus(field);
        }
        Ok(())
    }
}

fn ui_text(ui: &Ui, node: NodeId) -> String {
    ui.text(node).unwrap_or_default().to_string()
}

/// Adds a widget and binds it to one action.
pub(crate) fn bind_add(
    ui: &mut Ui,
    hits: &mut HitMap,
    parent: NodeId,
    widget: impl Into<Widget>,
    action: StoreAction,
) -> Result<NodeId, UiError> {
    let node = ui.add(parent, widget)?;
    hits.bind(node, action);
    Ok(node)
}

/// Binds `node` to `action`. An action that would start a second installation, update or
/// removal while one runs is shown disabled with the reason (APP-RULES: disabled with a
/// reason); the model ignores it meanwhile ([`Store::busy`]).
pub(crate) fn bind_operation(
    ui: &mut Ui,
    hits: &mut HitMap,
    store: &Store,
    node: NodeId,
    action: StoreAction,
) -> Result<(), UiError> {
    if store.busy() && crate::update::starts_operation(&action) {
        ui.set_disabled(node, true)?;
        ui.set_tooltip(node, Some(Label::key("store.app.busy")))?;
    }
    hits.bind(node, action);
    Ok(())
}

/// Builds the full screen for `store` into `ui`; fills `hits`.
pub fn build(ui: &mut Ui, store: &Store, hits: &mut HitMap) -> Result<(), UiError> {
    *hits = HitMap::default();
    ui.clear();
    ui.set_background(ColorRole::Ground);
    if is_compact(ui) {
        chrome::compact_root(ui, ui.root(), store, hits)?;
    } else {
        chrome::wide_root(ui, ui.root(), store, hits)?;
    }
    if let Some(app) = store.page.remove.clone() {
        states::remove_dialog(ui, store, hits, &app)?;
    }
    if let Some(app) = store.page.rollback.clone() {
        versions::rollback_dialog(ui, store, hits, &app)?;
    }
    Ok(())
}

/// What an app is called, as a `String` (for message args): by the catalogue; one that this
/// catalogue does not carry by its own signed manifest, which the launcher read; else by its id
/// in a readable form.
pub(crate) fn resolved_name(store: &Store, id: &str, ui: &Ui) -> String {
    if let Some(app) = store.entry(id) {
        return app.name.text(ui.env().lang).to_string();
    }
    let about = store.installed_app(id).and_then(|app| app.about.as_ref());
    let of_id = || ultar_ui::icon::family::name_of_id(id);
    about.map_or_else(of_id, |about| about.name.clone())
}

/// A block container (column) added to `parent`.
pub(crate) fn column(
    ui: &mut Ui,
    parent: NodeId,
    gap: Space,
    sizing: Sizing,
) -> Result<NodeId, UiError> {
    ui.add_sized(parent, Flex::column().gap(gap), sizing)
}

/// A spacer that soaks the remaining main-axis width in a row.
pub(crate) fn spacer(ui: &mut Ui, parent: NodeId) -> Result<NodeId, UiError> {
    ui.add_sized(parent, Flex::row(), Sizing::grow(1))
}

/// The catalogue `Loc` text as a data label in the UI language.
pub(crate) fn loc_label(loc: &Loc, ui: &Ui) -> Label {
    Label::data(loc.text(ui.env().lang))
}

/// [`resolved_name`] as a label (data).
pub(crate) fn app_name(store: &Store, id: &str, ui: &Ui) -> Label {
    Label::data(&resolved_name(store, id, ui))
}

/// Whether the compact (phone) layout is active for the current window size.
pub fn is_compact(ui: &Ui) -> bool {
    ui.size_class() == ultar_ui::tokens::SizeClass::Compact
}

/// Columns of the card grid: the board's four in a window as wide as the board; fewer in a
/// narrower one, where four left room for "…" instead of an app's name.
pub(crate) fn grid_columns(ui: &Ui) -> usize {
    // beside the cards: the sidebar and the page's edges
    const BESIDE: f32 = 240.0;
    const CARD: f32 = 250.0;
    let fits = ((ui.size().w - BESIDE) / CARD).floor();
    [2.0, 3.0, 4.0].iter().filter(|n| fits >= **n).count() + 1
}

/// What the tree was built for: a window that changes it is built anew.
pub fn shape(ui: &Ui) -> (ultar_ui::tokens::SizeClass, usize) {
    (ui.size_class(), grid_columns(ui))
}

/// The em-dash every board uses for "value comes at run time".
pub(crate) const DASH: &str = "—";

/// A byte count formatted for the current language, or `—` when unknown
/// (the boards' footnote: sizes come from the catalogue at run time).
pub(crate) fn size_text(bytes: Option<u64>, ui: &Ui) -> String {
    match bytes {
        Some(b) => ultar_i18n::units::format_size(b, ui.translator()),
        None => DASH.to_string(),
    }
}

/// The catalogue icon name mapped to the system icon set.
/// The sign of an app's symbol (plan §3.2, B9): a foreign app (Android, Windows, Linux) shows
/// its origin, an app of the family table its sign there, any other the catalogue's icon.
pub(crate) fn app_sign(app: &crate::catalog::CatalogApp) -> IconId {
    use ultar_ui::icon::family;
    if let Some(origin) = family::origin_sign(app.source.id()) {
        return origin;
    }
    family::app_symbol(&app.id).map_or_else(|| icon_by_name(&app.icon), |(_, sign)| sign)
}

pub(crate) fn icon_by_name(name: &str) -> IconId {
    IconId::ALL
        .iter()
        .copied()
        .find(|i| i.name() == name)
        .unwrap_or(IconId::Package)
}

/// A muted secondary text; it breaks into lines, a long one is never cut.
pub(crate) fn muted(
    ui: &mut Ui,
    parent: NodeId,
    label: Label,
    size: TypeSize,
) -> Result<NodeId, UiError> {
    ui.add(parent, paragraph(label, size, ColorRole::TextMuted))
}

/// Where the words of a card stand that are no rows, its title for one: as far from the card's
/// edge as the text of the rows, which bring that space themselves.
pub(crate) fn card_words(ui: &mut Ui, card: NodeId) -> Result<NodeId, UiError> {
    let space = Padding::symmetric(Space::S16, Space::S12);
    ui.add(card, Flex::column().gap(Space::S4).padding(space))
}

/// The summary on a card: two lines at most, the rest cut with "…" (the app page has it whole).
pub(crate) fn summary(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    let spec = TextSpec::new(TypeSize::S13).overflow(Overflow::Lines(2));
    let text = Text::new(label).spec(spec).color(ColorRole::TextMuted);
    ui.add(parent, text)
}

/// A text of `size` in `color` that breaks into lines.
pub(crate) fn paragraph(label: Label, size: TypeSize, color: ColorRole) -> Text {
    let spec = TextSpec::new(size).overflow(Overflow::Wrap);
    Text::new(label).spec(spec).color(color)
}

/// One line that ends in "…" when its place is too narrow (a name).
pub(crate) fn one_line(label: Label, spec: TextSpec) -> Text {
    Text::new(label).spec(spec.overflow(Overflow::Ellipsis))
}

/// The kind of the main button on an app page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainAction {
    Install,
    Update,
    Open,
    /// The catalogue names the app but this source carries no package for it (the image
    /// catalogue without a store server or a stick): nothing can be installed, so no
    /// button is offered.
    Unavailable,
    /// The catalogue does not carry this app (opened from the Installed list).
    InstalledOnly,
    /// A runtime component that is installed and current: nothing to start or remove here.
    Component,
    /// A runtime component that would take a part of the Linux area away.
    Blocked,
    /// A runtime component, but the service that installs it is not reachable.
    NoService,
}

pub(crate) fn main_action(store: &Store, app: &str) -> MainAction {
    if store.is_component(app) {
        return component::main_action(store, app);
    }
    let known = store.entry(app).is_some();
    if store.is_installed(app) {
        if known && store.update_available(app) && store.package_path(app).is_some() {
            MainAction::Update
        } else {
            MainAction::Open
        }
    } else if known && store.package_path(app).is_some() {
        MainAction::Install
    } else if known {
        MainAction::Unavailable
    } else {
        MainAction::InstalledOnly
    }
}

/// The percent of the running operation of this app (`Some(None)` = no number).
pub(crate) fn running_progress(store: &Store, app: &str) -> Option<Option<f32>> {
    match store.operation.as_ref().and_then(|o| o.state(app)) {
        Some(OpState::Running(percent)) => Some(*percent),
        _ => None,
    }
}

/// The percent of a running operation as its label, naming the part that runs: the
/// number runs once while the package is loaded and once more while the system checks and
/// unpacks it. A part that did not name itself shows the bare number.
pub(crate) fn percent_label(store: &Store, share: f32) -> Label {
    use crate::component::OpPhase;
    let percent = (share.clamp(0.0, 1.0) * 100.0).round();
    let key = match store.operation.as_ref().and_then(|o| o.phase) {
        Some(OpPhase::Download) => "store.progress.loading",
        Some(OpPhase::Unpack) => "store.progress.installing",
        _ => "store.progress.percent",
    };
    Label::key_count(key, "percent", i64::from(percent as i32))
}

/// What the main button says while its operation runs: the part with its percent; without a
/// number that the system installs it, and before the first part that it is being prepared.
pub(crate) fn running_label(store: &Store, percent: Option<f32>) -> Label {
    use crate::component::OpPhase;
    if let Some(share) = percent {
        return percent_label(store, share);
    }
    match store.operation.as_ref().and_then(|o| o.phase) {
        Some(OpPhase::Unpack) => Label::key("store.badge.running"),
        _ => Label::key("store.progress.preparing"),
    }
}

/// True when the no-space surface is open (it replaces the app page content).
pub(crate) fn no_space_open(store: &Store) -> bool {
    store
        .operation
        .as_ref()
        .is_some_and(|o| o.no_space_for.is_some())
}

pub(crate) fn no_space_app(store: &Store) -> Option<&str> {
    store
        .operation
        .as_ref()
        .and_then(|o| o.no_space_for.as_deref())
}
