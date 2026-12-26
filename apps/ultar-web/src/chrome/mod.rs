//! The browser window drawn with `ultar-ui`, exactly as the board "DesktopBottom" draws the
//! Ultar Browser (design/boards/project/DesktopBottom.dc.html; the title bar with the
//! window buttons is the compositor's): a tab strip (48, `raised`, closable tabs, new-tab
//! button), a toolbar (48: back, forward, reload, the address field, tracking protection,
//! downloads) and the page or the start page. How the two bars fit a narrow window: [`bars`].
//! Panels, the menu and dialogs: [`panels`].
//!
//! [`Chrome::update`] rebuilds the tree only when its structure changes (tabs, the shown
//! tab, start page or page) and otherwise sets states in place, so typing and focus are never
//! disturbed by page events.

mod bars;
pub mod library;
pub mod panels;
pub mod protection;
pub mod refused;
pub mod tab_list;
pub mod vault;
pub mod vault_forms;

use crate::engine::TabId;
use crate::privacy::gate::sites::Why;
use bars::Shown;
use protection::Protection;
use refused::{Buttons, Device, Offer};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Card, Icon, Label, PixelArea, SearchField, Text};

/// Height of the tab strip and of the toolbar: 48 plus the 1-point line under each (the
/// boards' CSS boxes are content-box).
pub const STRIP_HEIGHT: f32 = 49.0;
/// Width of the start page's search field (boards).
pub const START_FIELD_WIDTH: f32 = 480.0;
/// Longest tab label in characters.
pub const MAX_TAB_LABEL: usize = 24;

/// A clickable element of the window and its action of docs/referenz/CLICKS.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    /// Shows tab n (`browser.tab`).
    Tab(usize),
    /// Closes tab n (`browser.tabclose`).
    TabClose(usize),
    /// The list of all tabs, when they do not all have room (`browser.tabs`).
    AllTabs,
    /// New tab (`browser.newtab`).
    NewTab,
    /// Back (`browser.back`).
    Back,
    /// Forward (`browser.forward`).
    Forward,
    /// Reload (`browser.reload`); while loading the same place stops the load.
    Reload,
    /// The address field (`browser.address`).
    Address,
    /// The start page's search field (`browser.address`).
    StartSearch,
    /// Tracking protection (`browser.shield`).
    Shield,
    /// Downloads (`browser.downloads`).
    Downloads,
    /// The browser menu (`browser.menu`, board BrowserMenu).
    Menu,
    /// The page itself.
    Page,
    /// The button of the card in place of a page that was not opened: opens it in the home
    /// network (`browser.local.open`).
    OpenHome,
    /// The same button for an address outside of it (`browser.local.outside`).
    OpenOutside,
    /// The same button for a device that was opened by a name (`browser.local.address`).
    OpenAddress,
    /// The way back on the card in place of a page whose certificate is not taken
    /// (`browser.refused.back`).
    LeaveRefused,
}

impl Act {
    /// The action name of docs/referenz/CLICKS.md.
    pub fn name(self) -> &'static str {
        match self {
            Act::Tab(_) => "browser.tab",
            Act::TabClose(_) => "browser.tabclose",
            Act::AllTabs => "browser.tabs",
            Act::NewTab => "browser.newtab",
            Act::Back => "browser.back",
            Act::Forward => "browser.forward",
            Act::Reload => "browser.reload",
            Act::Address | Act::StartSearch => "browser.address",
            Act::Shield => "browser.shield",
            Act::Downloads => "browser.downloads",
            Act::Menu => "browser.menu",
            Act::Page => "browser.page",
            Act::OpenHome => "browser.local.open",
            Act::OpenOutside => "browser.local.outside",
            Act::OpenAddress => "browser.local.address",
            Act::LeaveRefused => "browser.refused.back",
        }
    }
}

/// One tab as the strip shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabView {
    /// Title or host; `None` shows "New tab" ("Private tab" for a private one).
    pub title: Option<String>,
    /// Private tab.
    pub private: bool,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// The tabs.
    pub tabs: Vec<TabView>,
    /// The shown tab.
    pub active: usize,
    /// History behind.
    pub can_back: bool,
    /// History ahead.
    pub can_forward: bool,
    /// Loading.
    pub loading: bool,
    /// Address of the shown tab (empty on the start page).
    pub address: String,
    /// Whether ads and trackers are blocked on the shown page.
    pub protection: Protection,
    /// The shown tab is on the start page.
    pub start_page: bool,
    /// The page of the shown tab was not opened, and why.
    pub refused: Option<Why>,
    /// What the card in its place offers.
    pub offer: Offer,
    /// The engine tab shown (the page picture belongs to it).
    pub page: Option<TabId>,
}

/// A part of the window's middle that is as wide as on its board, or as the window allows.
#[derive(Debug, Clone, Copy)]
struct Broad {
    node: NodeId,
    /// How wide on the board.
    most: f32,
    /// What it leaves free beside it, on both sides together.
    sides: f32,
    /// How wide it stands.
    stands: f32,
}

impl Broad {
    fn new(node: NodeId, most: f32, sides: f32) -> Broad {
        let stands = 0.0;
        Broad {
            node,
            most,
            sides,
            stands,
        }
    }

    /// It stands in the window whole, however narrow that is.
    fn fit(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        let wide = self.most.min((ui.size().w - self.sides).max(0.0));
        if wide != self.stands {
            self.stands = wide;
            ui.set_sizing(self.node, Sizing::width(wide))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Structure {
    /// A window of the compact class.
    compact: bool,
    /// The tabs that have room.
    shown: Shown,
    tabs: Vec<bool>,
    active: usize,
    start_page: bool,
    refused: Option<Why>,
    offer: Offer,
    /// The address the card in place of a page speaks of.
    of: Option<String>,
}

impl Structure {
    /// What the window is built like for `view`, when it showed the tabs `before`.
    fn of(ui: &Ui, view: &View, before: Shown) -> Structure {
        Structure {
            compact: bars::compact(ui),
            shown: Shown::of(ui, view.tabs.len(), view.active, before),
            tabs: view.tabs.iter().map(|t| t.private).collect(),
            active: view.active,
            start_page: view.start_page,
            refused: view.refused,
            offer: view.offer,
            of: view.refused.is_some().then(|| view.address.clone()),
        }
    }
}

impl Structure {
    /// Whether only the window's width is another one than in `other`.
    fn same_page(&self, other: &Structure) -> bool {
        let as_wide = Structure {
            compact: self.compact,
            shown: self.shown,
            ..other.clone()
        };
        *self == as_wide
    }
}

/// What the tree was built for, what was set in place since, and the nodes only some views have.
#[derive(Debug, Clone)]
struct Built {
    structure: Structure,
    loading: bool,
    protection: Protection,
    /// The address has the toolbar to itself ([`Chrome::make_room`]).
    typing: bool,
    /// What the address said last while nobody typed in it.
    rests: String,
    /// What the tabs of the strip are called.
    names: Vec<Label>,
    /// How wide their names stand.
    sizings: Vec<Sizing>,
    /// The button that lists all tabs, when they do not all have room.
    all_tabs: Option<NodeId>,
    /// The line below the start page's search field.
    note: Option<NodeId>,
    /// The start page's search field, as wide as there is room.
    search: Option<Broad>,
    /// The buttons of the card in place of a page that was not opened.
    card: Buttons,
}

/// What [`Chrome::update`] built anew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anew {
    /// Nothing: the states were set in place.
    Nothing,
    /// The two bars, for a window of another width: what is open stays, but hangs on no button.
    Bars,
    /// The window (open panels were closed by it).
    Window,
}

/// The nodes of the window.
#[derive(Debug, Clone)]
pub struct Chrome {
    /// Tab strip region.
    pub strip: NodeId,
    /// Toolbar region.
    pub toolbar: NodeId,
    /// (tab button, close button) per tab, in strip order: of those that have room.
    pub tabs: Vec<(NodeId, NodeId)>,
    /// The chip around each tab.
    pub chips: Vec<NodeId>,
    /// New tab button.
    pub new_tab: NodeId,
    /// Back.
    pub back: NodeId,
    /// Forward (in a compact window the menu button, which has it; so with the next ones).
    pub forward: NodeId,
    /// Reload or stop.
    pub reload: NodeId,
    /// Address field.
    pub address: NodeId,
    /// Tracking protection button.
    pub shield: NodeId,
    /// Downloads button.
    pub downloads: NodeId,
    /// The menu button at the end of the toolbar.
    pub menu: NodeId,
    /// The page picture (when a page is shown).
    pub page: Option<NodeId>,
    /// The start page's search field (on the start page).
    pub start_search: Option<NodeId>,
    built: Built,
}

impl Chrome {
    /// Builds the window for `view` into an empty `ui`.
    pub fn build(ui: &mut Ui, view: &View) -> Result<Chrome, UiError> {
        bars::set_targets(ui);
        let structure = Structure::of(ui, view, Shown::default());
        Chrome::build_as(ui, view, structure)
    }

    fn build_as(ui: &mut Ui, view: &View, structure: Structure) -> Result<Chrome, UiError> {
        ui.clear();
        ui.set_background(ColorRole::Surface);
        ui.set_root_flex(Flex::column());
        let mut chrome = Chrome::add_bars(ui, view, structure)?;
        chrome.add_content(ui, view)?;
        chrome.sync(ui, view)?;
        Ok(chrome)
    }

    fn add_content(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let root = ui.root();
        if let Some(why) = view.refused {
            self.built.card = refused::add_refused(ui, view, why)?;
            return Ok(());
        }
        if !view.start_page {
            self.page = Some(ui.add_sized(
                root,
                PixelArea::new(Label::key("web.page")),
                Sizing::grow(1),
            )?);
            return Ok(());
        }
        let page_flex = Flex::column()
            .main(MainAlign::Center)
            .cross(CrossAlign::Center)
            .gap(Space::S24);
        let start = ui.add_sized(
            root,
            Card::region(ColorRole::Surface, BarEdge::Top).flex(page_flex),
            Sizing::grow(1),
        )?;
        let head = ui.add(start, Flex::row().cross(CrossAlign::Center).gap(Space::S12))?;
        ui.add(head, Icon::new(IconId::Mark).color(ColorRole::AccentText))?;
        let title = TextSpec::title(TypeSize::S20).weight(Weight::Bold);
        ui.add(head, Text::new(Label::key("web.title")).spec(title))?;
        let field = SearchField::new(Label::key("web.start.search"))
            .placeholder(Label::key("web.start.search"));
        let search = ui.add(start, field.max_len(crate::url::MAX_URL))?;
        let sides = 2.0 * Space::S16.points();
        self.built.search = Some(Broad::new(search, START_FIELD_WIDTH, sides));
        // (in a narrow window it takes several lines)
        let line = ui.add(start, bars::row(Space::S16, Space::S4))?;
        ui.add(
            line,
            Icon::new(IconId::Block).small().color(ColorRole::TextMuted),
        )?;
        let note = panels::small(protection::start_note(view));
        self.built.note = Some(ui.add(line, note)?);
        self.start_search = Some(search);
        Ok(())
    }

    /// Brings the window to `view`: rebuilds what has another structure now, else sets states.
    pub fn update(&mut self, ui: &mut Ui, view: &View) -> Result<Anew, UiError> {
        bars::set_targets(ui);
        let structure = Structure::of(ui, view, self.built.structure.shown);
        if !structure.same_page(&self.built.structure) {
            let focus = ui.focused().and_then(|f| self.act(f));
            *self = Chrome::build_as(ui, view, structure)?;
            // (the page had the keyboard: on the card that stands in its place it is "Back")
            let node = focus.and_then(|a| self.node(a)).or(self.built.card.leave);
            if let Some(node) = node {
                let _ = ui.focus(node);
            }
            return Ok(Anew::Window);
        }
        if structure != self.built.structure {
            self.rebuild_bars(ui, view, structure)?;
            return Ok(Anew::Bars);
        }
        self.sync(ui, view)?;
        Ok(Anew::Nothing)
    }

    fn sync(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        self.name_tabs(ui, view)?;
        self.sync_toolbar(ui, view)?;
        if let Some(search) = &mut self.built.search {
            search.fit(ui)?;
        }
        self.built.card.fit(ui)
    }

    /// `true` while the page loads: the reload place is the stop button.
    pub fn is_loading(&self) -> bool {
        self.built.loading
    }

    /// The element a node is.
    pub fn act(&self, node: NodeId) -> Option<Act> {
        if let Some(act) = self.bar_act(node) {
            return Some(act);
        }
        if Some(node) == self.start_search {
            return Some(Act::StartSearch);
        }
        if Some(node) == self.built.card.leave {
            return Some(Act::LeaveRefused);
        }
        if Some(node) == self.built.card.open {
            return Some(match self.built.structure.offer {
                Offer::NewTab => Act::OpenOutside,
                Offer::Back(Some(Device::Named(_))) => Act::OpenAddress,
                _ => Act::OpenHome,
            });
        }
        (Some(node) == self.page).then_some(Act::Page)
    }

    /// The node of an element.
    pub fn node(&self, act: Act) -> Option<NodeId> {
        Some(match act {
            Act::Tab(i) => self.tab(i)?.0,
            Act::TabClose(i) => self.tab(i)?.1,
            Act::AllTabs => self.built.all_tabs?,
            Act::NewTab => self.new_tab,
            Act::Back => self.back,
            Act::Forward => self.forward,
            Act::Reload => self.reload,
            Act::Address => self.address,
            Act::StartSearch => self.start_search?,
            Act::Shield => self.shield,
            Act::Downloads => self.downloads,
            Act::Menu => self.menu,
            Act::Page => self.page?,
            Act::OpenHome | Act::OpenOutside | Act::OpenAddress => self.built.card.open?,
            Act::LeaveRefused => self.built.card.leave?,
        })
    }
}
