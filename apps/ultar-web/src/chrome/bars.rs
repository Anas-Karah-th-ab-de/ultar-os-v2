//! The two bars at the top of the window, as wide as it is.
//!
//! **Tabs.** While there is room every tab is as wide as its name. Then the tabs share the room,
//! the long names giving way first, each at least [`TAB_LEAST`] wide. When not even that is
//! enough some of them stand there, the shown one among them, and a button beside them lists all
//! (`browser.tabs`). "New tab" never leaves the window.
//!
//! **Toolbar.** In a window of the compact class (a phone, a window docked beside another) it has
//! "Back", the address and the menu, with targets for a finger (board BrowserCompact). "Forward"
//! and "Reload" stand in the menu there, where the downloads and the panel of the page stand
//! anyway. The address shows the site alone, and the end of a site that is too long: the rest
//! would leave no room for the name. While the person types in the address it is whole and has the
//! toolbar to itself (board BrowserCompactTyping).

use super::{refused::Buttons, tab_list, Act};
use super::{Built, Chrome, Structure, TabView, View, MAX_TAB_LABEL, STRIP_HEIGHT};
use crate::url;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Length, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, InputMode, SizeClass, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Button, ButtonVariant, Card, IconButton, Label, SearchField};

/// Least width of a tab beside its "Close": a few letters of its name.
const TAB_LEAST: f32 = 2.0 * Space::S32.points();
/// Space between two parts of the tab strip.
const TAB_GAP: Space = Space::S4;
/// Space beside the tab strip.
const TAB_SIDES: Space = Space::S8;
/// The edge a chip draws after its "Close" (boards).
const EDGE: f32 = ultar_ui::tokens::size::BORDER;

/// The tabs the strip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Shown {
    /// The first of them.
    pub(super) first: usize,
    /// How many.
    pub(super) count: usize,
    /// Not all: the button that lists them stands beside them.
    pub(super) some: bool,
}

impl Shown {
    /// The tabs that have room when there are `tabs`, `active` among them. Those that stood there
    /// (`before`) stay while they can: a tab does not run away from under the pointer.
    pub(super) fn of(ui: &Ui, tabs: usize, active: usize, before: Shown) -> Shown {
        let (target, gap) = (ui.input_mode().min_target(), TAB_GAP.points());
        let fit = |room: f32| ((room + gap) / (TAB_LEAST + target + EDGE + gap)).max(1.0) as usize;
        // beside them stands "New tab"
        let room = ui.size().w - 2.0 * TAB_SIDES.points() - gap - target;
        if tabs <= fit(room) {
            return Shown {
                count: tabs,
                ..Shown::default()
            };
        }
        let count = fit(room - gap - target).min(tabs);
        let least = (active + 1).saturating_sub(count);
        let first = before.first.clamp(least, active);
        Shown {
            first: first.min(tabs - count),
            count,
            some: true,
        }
    }
}

/// `true` in a window of the compact class.
pub(super) fn compact(ui: &Ui) -> bool {
    ui.size_class() == SizeClass::Compact
}

/// A narrow window is one for the finger: a phone's, or as small as a phone's.
pub(super) fn set_targets(ui: &mut Ui) {
    ui.set_input_mode(match compact(ui) {
        true => InputMode::Touch,
        false => InputMode::Pointer,
    });
}

/// The width of the longest of the names `wide`, so that all of them have the `room`: the longest
/// give way first.
fn widest(wide: &[f32], mut room: f32) -> f32 {
    let mut sorted = wide.to_vec();
    sorted.sort_by(f32::total_cmp);
    for (n, name) in sorted.iter().enumerate() {
        let share = room / (sorted.len() - n) as f32;
        if *name > share {
            return share.floor().max(0.0);
        }
        room -= name;
    }
    f32::MAX
}

pub(super) fn tab_label(view: &TabView) -> Label {
    match &view.title {
        Some(text) if text.chars().count() > MAX_TAB_LABEL => {
            let cut: String = text.chars().take(MAX_TAB_LABEL - 1).collect();
            Label::data(&format!("{cut}…"))
        }
        Some(text) => Label::data(text),
        None if view.private => Label::key("web.tab.private"),
        None => Label::key("web.tab.new"),
    }
}

pub(super) fn close_name(label: &Label, ui: &Ui) -> Label {
    let name = label.resolve(ui.translator()).into_owned();
    Label::key_with("web.tab.close", &[("name", &name)])
}

/// A row whose parts sit in the middle of its height, `sides` from its ends.
pub(super) fn row(sides: Space, gap: Space) -> Flex {
    let padding = Padding {
        start: Some(sides),
        end: Some(sides),
        top: None,
        bottom: None,
    };
    let row = Flex::row().cross(CrossAlign::Center);
    row.gap(gap).padding(padding)
}

fn sizing() -> Sizing {
    Sizing {
        width: Length::Auto,
        height: Length::Points(STRIP_HEIGHT),
        grow: 0,
    }
}

fn sign(icon: IconId, key: &str) -> IconButton {
    IconButton::new(icon, Label::key(key))
}

fn reload(loading: bool) -> IconButton {
    match loading {
        true => sign(IconId::Close, "web.stop"),
        false => sign(IconId::Reload, "web.reload"),
    }
}

/// The address field. A web address reads left to right also in an Arabic window (it showed as
/// `/https://…` with the slash on the left, OFFEN-PLAN 11.24 (d)).
fn address() -> ultar_ui::widgets::TextField {
    let name = || Label::key("web.address");
    let field = SearchField::new(name()).placeholder(name());
    let field = field.max_len(url::MAX_URL).into_field();
    field.direction(ultar_ui::widgets::TextDirection::Ltr)
}

impl Chrome {
    /// The bars alone built anew, for a window of another width: what stands below them and what
    /// is open above stays, and so does what the person types in the address.
    pub(super) fn rebuild_bars(
        &mut self,
        ui: &mut Ui,
        view: &View,
        structure: Structure,
    ) -> Result<(), UiError> {
        let focus = ui.focused().and_then(|f| self.bar_act(f));
        let typed = match focus {
            Some(Act::Address) => Some(ui.text(self.address)?.to_owned()),
            _ => None,
        };
        ui.remove(self.strip)?;
        ui.remove(self.toolbar)?;
        let bars = Chrome::add_bars(ui, view, structure)?;
        let root = ui.root();
        for _ in [bars.toolbar, bars.strip] {
            let last = ui.children(root).len().saturating_sub(1);
            ui.move_child(root, last, 0)?;
        }
        *self = Chrome {
            page: self.page,
            start_search: self.start_search,
            built: Built {
                protection: self.built.protection,
                note: self.built.note,
                search: self.built.search,
                card: self.built.card,
                ..bars.built
            },
            ..bars
        };
        self.sync(ui, view)?;
        if let Some(typed) = typed {
            ui.set_text(self.address, &typed)?;
        }
        if let Some(node) = focus.and_then(|act| self.node(act)) {
            let _ = ui.focus(node);
        }
        Ok(())
    }

    /// The tab strip and the toolbar.
    pub(super) fn add_bars(
        ui: &mut Ui,
        view: &View,
        structure: Structure,
    ) -> Result<Chrome, UiError> {
        let root = ui.root();
        let strip = Card::region(ColorRole::Raised, BarEdge::Bottom);
        let strip = ui.add_sized(root, strip.flex(row(TAB_SIDES, TAB_GAP)), sizing())?;
        let mut chrome = Chrome::add_toolbar(ui, view, structure, strip)?;
        chrome.add_tabs(ui, view)?;
        Ok(chrome)
    }

    /// The toolbar; the strip's nodes are filled in by [`Chrome::add_tabs`].
    fn add_toolbar(
        ui: &mut Ui,
        view: &View,
        structure: Structure,
        strip: NodeId,
    ) -> Result<Chrome, UiError> {
        let sides = match structure.compact {
            true => Space::S8,
            false => Space::S12,
        };
        let bar = Card::region(ColorRole::Surface, BarEdge::Bottom).flex(row(sides, Space::S8));
        let bar = ui.add_sized(ui.root(), bar, sizing())?;
        let back = ui.add(bar, sign(IconId::Back, "web.back"))?;
        let mut before = Vec::new();
        if !structure.compact {
            before.push(ui.add(bar, sign(IconId::Forward, "web.forward"))?);
            before.push(ui.add(bar, reload(false))?);
        }
        let address = ui.add_sized(bar, address(), Sizing::grow(1))?;
        let mut after = Vec::new();
        if !structure.compact {
            after.push(ui.add(bar, view.protection.button())?);
            after.push(ui.add(bar, sign(IconId::Download, "web.downloads"))?);
        }
        let menu = ui.add(bar, sign(IconId::More, "web.menu"))?;
        // (what a compact window has no button for hangs on the menu's)
        let of = |list: &[NodeId], at: usize| list.get(at).copied().unwrap_or(menu);
        Ok(Chrome {
            strip,
            toolbar: bar,
            tabs: Vec::new(),
            chips: Vec::new(),
            new_tab: strip,
            back,
            forward: of(&before, 0),
            reload: of(&before, 1),
            address,
            shield: of(&after, 0),
            downloads: of(&after, 1),
            menu,
            page: None,
            start_search: None,
            built: Built {
                structure,
                loading: false,
                protection: view.protection,
                typing: false,
                rests: String::new(),
                names: Vec::new(),
                sizings: Vec::new(),
                all_tabs: None,
                note: None,
                search: None,
                card: Buttons::default(),
            },
        })
    }

    /// The tabs that have room, the button that lists all when these are not all, "New tab".
    fn add_tabs(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let Shown { first, count, some } = self.built.structure.shown;
        for (i, tab) in view.tabs.iter().enumerate().skip(first).take(count) {
            let shown = i == view.active;
            let chip = Card::chip(shown).flex(Flex::row().cross(CrossAlign::Center));
            let chip = ui.add(self.strip, chip)?;
            let label = tab_label(tab);
            let mut button = Button::new(label.clone());
            button.variant = ButtonVariant::Tab(shown);
            if tab.private {
                button = button.icon(IconId::Eye);
            }
            let button = ui.add(chip, button)?;
            let close = ui.add(chip, IconButton::new(IconId::Close, close_name(&label, ui)))?;
            // The chip's 1-point border after the close button (boards).
            ui.add_sized(chip, Flex::row(), Sizing::width(EDGE))?;
            self.chips.push(chip);
            self.tabs.push((button, close));
        }
        if some {
            let name = tab_list::name(view.tabs.len());
            let all = ui.add(self.strip, IconButton::new(IconId::ChevronDown, name))?;
            self.built.all_tabs = Some(all);
        }
        self.new_tab = ui.add(self.strip, sign(IconId::Plus, "web.tab.new"))?;
        Ok(())
    }

    /// The names of the tabs, and how the tabs share the room.
    pub(super) fn name_tabs(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let shown = view.tabs.iter().skip(self.built.structure.shown.first);
        let names: Vec<Label> = shown.take(self.tabs.len()).map(tab_label).collect();
        for (n, (button, close)) in self.tabs.iter().enumerate() {
            let Some(label) = names.get(n) else {
                continue;
            };
            if self.built.names.get(n) != Some(label) {
                ui.set_label(*button, label.clone())?;
                let name = close_name(label, ui);
                ui.set_accessible_name(*close, Some(name))?;
            }
        }
        self.built.names = names;
        self.share_strip(ui)
    }

    /// Takes from the longest names what the strip lacks.
    fn share_strip(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        let target = ui.input_mode().min_target();
        let signs = 1 + usize::from(self.built.all_tabs.is_some());
        let gaps = (self.tabs.len() + signs).saturating_sub(1) as f32 * TAB_GAP.points();
        let chips = self.tabs.len() as f32 * (target + EDGE);
        let room = ui.size().w - 2.0 * TAB_SIDES.points() - gaps - signs as f32 * target - chips;
        let mut wide = Vec::new();
        for (button, _) in &self.tabs {
            wide.push(ui.button_width(*button)?);
        }
        let most = widest(&wide, room);
        let sizings = wide.iter().map(|w| match *w > most {
            true => Sizing::width(most),
            false => Sizing::AUTO,
        });
        let sizings: Vec<Sizing> = sizings.collect();
        for (n, sizing) in sizings.iter().enumerate() {
            if self.built.sizings.get(n) != Some(sizing) {
                ui.set_sizing(self.tabs[n].0, *sizing)?;
            }
        }
        self.built.sizings = sizings;
        Ok(())
    }

    /// What the buttons of the toolbar can do now, and the address.
    pub(super) fn sync_toolbar(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let compact = self.is_compact();
        if !self.built.typing {
            ui.set_disabled(self.back, !view.can_back)?;
        }
        if !compact {
            ui.set_disabled(self.forward, !view.can_forward)?;
        }
        if ui.focused() != Some(self.address) {
            self.show_address(ui, view)?;
        }
        if view.loading != self.built.loading {
            if !compact {
                self.swap_reload(ui, view.loading)?;
            }
            self.built.loading = view.loading;
        }
        if view.protection != self.built.protection {
            self.show_protection(ui, view)?;
        }
        Ok(())
    }

    /// What the address says while nobody types in it.
    fn show_address(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let alone = self.is_compact() && !self.built.typing;
        let shown = match alone {
            true => {
                // (that a page is not encrypted stands there however long its site is)
                let (scheme, host) = url::split_plain(url::site(&view.address));
                ui.fitting_end(self.address, scheme, host)?
            }
            false => view.address.clone(),
        };
        if ui.text(self.address)? != shown {
            ui.set_text(self.address, &shown)?;
        }
        // (the site is what is in view of a long address: what stands behind it a page writes as
        // it likes, with the name of another site in it)
        ui.set_caret(self.address, url::site_end(&shown))?;
        self.built.rests = shown;
        Ok(())
    }

    /// Reload and stop share one place: while loading the button is "Stop loading".
    fn swap_reload(&mut self, ui: &mut Ui, loading: bool) -> Result<(), UiError> {
        let focused = ui.focused() == Some(self.reload);
        ui.remove(self.reload)?;
        self.reload = ui.add(self.toolbar, reload(loading))?;
        let last = ui.children(self.toolbar).len().saturating_sub(1);
        ui.move_child(self.toolbar, last, 2)?;
        if focused {
            let _ = ui.focus(self.reload);
        }
        Ok(())
    }

    /// `true` in a window of the compact class.
    pub fn is_compact(&self) -> bool {
        self.built.structure.compact
    }

    /// `true` while the address has the toolbar to itself.
    pub fn is_typing(&self) -> bool {
        self.built.typing
    }

    /// In a compact window the address has the toolbar to itself while the person types in it
    /// (`typing`); else "Back" and the menu stand beside it. The address is whole then: `true`
    /// when it took the place of the site's name.
    pub(crate) fn make_room(
        &mut self,
        ui: &mut Ui,
        view: &View,
        typing: bool,
    ) -> Result<bool, UiError> {
        if typing == self.built.typing || !self.is_compact() {
            return Ok(false);
        }
        self.built.typing = typing;
        if typing {
            ui.remove(self.back)?;
            ui.remove(self.menu)?;
            let whole = ui.text(self.address)? == self.built.rests;
            if whole {
                ui.set_text(self.address, &view.address)?;
            }
            return Ok(whole);
        }
        self.back = ui.add(self.toolbar, sign(IconId::Back, "web.back"))?;
        ui.move_child(self.toolbar, 1, 0)?;
        self.menu = ui.add(self.toolbar, sign(IconId::More, "web.menu"))?;
        (self.forward, self.reload) = (self.menu, self.menu);
        (self.shield, self.downloads) = (self.menu, self.menu);
        self.sync_toolbar(ui, view)?;
        Ok(false)
    }

    /// The element of the bars that `node` is.
    pub(super) fn bar_act(&self, node: NodeId) -> Option<Act> {
        let first = self.built.structure.shown.first;
        if let Some(i) = self.tabs.iter().position(|t| t.0 == node) {
            return Some(Act::Tab(first + i));
        }
        if let Some(i) = self.tabs.iter().position(|t| t.1 == node) {
            return Some(Act::TabClose(first + i));
        }
        if Some(node) == self.built.all_tabs {
            return Some(Act::AllTabs);
        }
        // (the menu before what hangs on it in a compact window)
        let fixed = [
            (self.new_tab, Act::NewTab),
            (self.back, Act::Back),
            (self.address, Act::Address),
            (self.menu, Act::Menu),
            (self.forward, Act::Forward),
            (self.reload, Act::Reload),
            (self.shield, Act::Shield),
            (self.downloads, Act::Downloads),
        ];
        let found = fixed.iter().find(|(n, _)| *n == node);
        found.map(|(_, act)| *act)
    }

    /// The nodes of tab `i`, when it has room in the strip.
    pub(super) fn tab(&self, i: usize) -> Option<&(NodeId, NodeId)> {
        let first = self.built.structure.shown.first;
        self.tabs.get(i.checked_sub(first)?)
    }
}
