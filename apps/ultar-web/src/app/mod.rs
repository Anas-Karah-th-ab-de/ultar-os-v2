//! The browser: one window of tabs over a [`WebEngine`]. It turns clicks and keys
//! ([`input`]), engine events ([`events`]) and panel answers ([`overlay`]) into engine
//! commands and model changes, and keeps the window ([`crate::chrome`]) in step.
//! Nothing here draws or talks to the compositor: [`crate::window`] does that, the tests
//! drive this type headless.

mod actions;
pub mod activity;
mod address;
pub mod ask;
mod certificate;
mod events;
mod film;
mod fingers;
mod forms;
pub mod handoff;
mod home;
mod input;
pub mod library;
mod overlay;
mod page;
pub mod page_context;
pub mod page_ui;
mod paste;
mod places;
mod tab_list;
mod text;
mod vault;
mod vault_keep;

pub use ask::{Asker, NoDialog, SystemAnswer};
#[cfg(feature = "bus")]
pub use handoff::BusFiles;
pub use handoff::{FilesApp, Handoff, HandoffError};
pub use overlay::Overlay;
pub use page_ui::{FileAnswer, FileSource, NoFiles, SaveTarget};

use crate::chrome::protection::Protection;
use crate::chrome::{Anew, Chrome, TabView, View};
use crate::engine::{EngineError, EngineEvent, PermissionKind, RequestId, TabId, WebEngine};
use crate::model::bookmarks::Bookmarks;
use crate::model::downloads::Downloads;
use crate::model::history::History;
use crate::model::homes::Homes;
use crate::model::permissions::SitePermissions;
use crate::model::settings::Settings;
use crate::model::store::StoreError;
use crate::model::tabs::{Tab, Tabs};
use crate::privacy::gate::sites::Sites;
use std::collections::VecDeque;
use std::fmt;
use std::path::PathBuf;
use ultar_ui::ui::{Rebuild, Ui, UiError};

/// Most permission requests waiting for an answer.
pub const MAX_PENDING_PROMPTS: usize = 16;
/// History visits after which the history file is written.
const SAVE_EVERY: u32 = 20;

/// Where the browser keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Profile folder (settings, history, site permissions).
    pub profile: PathBuf,
    /// Downloads folder.
    pub downloads: PathBuf,
}

impl Paths {
    fn settings(&self) -> PathBuf {
        self.profile.join("settings.tsv")
    }
    fn history(&self) -> PathBuf {
        self.profile.join("history.tsv")
    }
    fn bookmarks(&self) -> PathBuf {
        self.profile.join("bookmarks.tsv")
    }
    fn permissions(&self) -> PathBuf {
        self.profile.join("permissions.tsv")
    }
    /// (A file of its own: an older browser takes a line it does not know in the other one for
    /// damage, and does not start.)
    fn homes(&self) -> PathBuf {
        self.profile.join("home.tsv")
    }
}

/// Why the browser stopped or refused.
#[derive(Debug)]
pub enum AppError {
    /// The engine failed.
    Engine(EngineError),
    /// The window tree refused an operation.
    Ui(UiError),
    /// A state file could not be read or written.
    Store(StoreError),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Engine(e) => write!(f, "{e}"),
            AppError::Ui(e) => write!(f, "{e}"),
            AppError::Store(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<EngineError> for AppError {
    fn from(e: EngineError) -> AppError {
        AppError::Engine(e)
    }
}

impl From<UiError> for AppError {
    fn from(e: UiError) -> AppError {
        AppError::Ui(e)
    }
}

impl From<StoreError> for AppError {
    fn from(e: StoreError) -> AppError {
        AppError::Store(e)
    }
}

/// A permission request waiting for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// The tab that asked.
    pub tab: TabId,
    /// The engine's request.
    pub request: RequestId,
    /// The site.
    pub host: String,
    /// What it asks for.
    pub kind: PermissionKind,
}

/// The browser's model.
#[derive(Debug, Default)]
pub struct State {
    /// Tabs.
    pub tabs: Tabs,
    /// Settings.
    pub settings: Settings,
    /// History (never of private tabs).
    pub history: History,
    /// The pages the person keeps.
    pub bookmarks: Bookmarks,
    /// Remembered site permissions.
    pub permissions: SitePermissions,
    /// Answers given in private tabs (forgotten with the window).
    pub private_permissions: SitePermissions,
    /// The addresses in the home network the person lets it open.
    pub homes: Homes,
    /// Downloads of this session.
    pub downloads: Downloads,
    /// Requests waiting for the system dialog.
    pub prompts: VecDeque<Pending>,
    /// What pages ask: dialogs, `<select>` lists, files, context menus (`page_ui.rs`).
    page: page_ui::PageQuestions,
    unsaved_visits: u32,
}

/// The parts of the system the browser talks to.
struct Outside {
    /// The way to the system dialog for site permissions.
    asker: Box<dyn Asker>,
    /// The request the system dialog is asked about now.
    asking: Option<Pending>,
    /// The device mesh hears what page is in front (OFFEN-PLAN 6.4), and what it heard last.
    reporter: Box<dyn activity::Reporter>,
    reported: Option<activity::Page>,
    /// Which sites the engine's way out reached (`with_sites`).
    sites: Sites,
    /// The way into the home network (`with_home`).
    home: home::HomeWay,
    /// What the engine told while something was held, and whether the window is out of date.
    told: Vec<EngineEvent>,
    late: Rebuild,
}

impl Default for Outside {
    /// Nothing of it is there: every request is refused, nobody is told anything.
    fn default() -> Outside {
        Outside {
            asker: Box::new(NoDialog),
            asking: None,
            reporter: Box::new(activity::NoMesh),
            reported: None,
            sites: Sites::default(),
            home: home::HomeWay::default(),
            told: Vec::new(),
            late: Rebuild::default(),
        }
    }
}

/// One browser window.
pub struct Browser<E: WebEngine> {
    engine: E,
    ui: Ui,
    chrome: Chrome,
    state: State,
    overlay: Overlay,
    paths: Option<Paths>,
    handoff: Box<dyn Handoff>,
    page: page::PageView,
    toast_id: u32,
    closed: bool,
    /// The engine host is gone; the window stays ([`Browser::engine_lost`]).
    engine_gone: bool,
    /// The parts of the system it talks to.
    outside: Outside,
    /// The typing in a text field of the page (`text.rs`).
    text: text::PageText,
    /// The password vault (`vault.rs`).
    vault: vault::Passwords,
    /// The addresses the open menu offers, as they were when it opened (`places.rs`).
    offered: Vec<String>,
}

impl<E: WebEngine> fmt::Debug for Browser<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Browser")
            .field("tabs", &self.state.tabs.len())
            .field("overlay", &self.overlay)
            .finish()
    }
}

impl<E: WebEngine> Browser<E> {
    /// A window with one tab on the start page (or at `url`). With `paths` the settings,
    /// history and site permissions are read from and written to the profile.
    pub fn new(
        engine: E,
        mut ui: Ui,
        paths: Option<Paths>,
        handoff: Box<dyn Handoff>,
    ) -> Result<Browser<E>, AppError> {
        let mut state = State::default();
        if let Some(p) = &paths {
            state.settings = Settings::load(&p.settings())?;
            state.history = History::load(&p.history())?;
            state.bookmarks = Bookmarks::load(&p.bookmarks())?;
            state.permissions = SitePermissions::load(&p.permissions())?;
            state.homes = Homes::load(&p.homes())?;
        }
        let empty = View {
            tabs: Vec::new(),
            active: 0,
            can_back: false,
            can_forward: false,
            loading: false,
            address: String::new(),
            protection: Protection::of(engine.filter(), true),
            start_page: true,
            refused: None,
            offer: Default::default(),
            page: None,
        };
        let chrome = Chrome::build(&mut ui, &empty)?;
        let mut passwords = vault::Passwords::default();
        if let Some(p) = &paths {
            let documents = p.downloads.parent().map(|h| h.join("Documents"));
            let folders = documents.into_iter().chain([p.downloads.clone()]);
            passwords.set_folders(folders.collect());
            passwords.set_own(p.profile.clone());
        }
        let mut browser = Browser {
            engine,
            ui,
            chrome,
            state,
            overlay: Overlay::None,
            paths,
            handoff,
            page: page::PageView::default(),
            toast_id: 0,
            closed: false,
            engine_gone: false,
            outside: Outside::default(),
            text: text::PageText::default(),
            vault: passwords,
            offered: Vec::new(),
        };
        browser.new_tab(false)?;
        Ok(browser)
    }

    /// The page in front is told to `reporter` (the device mesh).
    pub fn with_reporter(mut self, reporter: Box<dyn activity::Reporter>) -> Browser<E> {
        self.outside.reporter = reporter;
        self
    }

    /// The engine's way out says in `sites` what it did not reach, and why: the window shows it.
    pub fn with_sites(mut self, sites: Sites) -> Browser<E> {
        self.outside.sites = sites;
        self
    }

    fn report_page(&mut self) {
        let tab = self.state.tabs.active();
        // (a device of the home network is none for the person's other devices, wherever they are)
        let home = tab.is_some_and(|t| self.at_home(t).is_some());
        let now = activity::in_front(&self.state.tabs).filter(|_| !home);
        if self.outside.reported != now {
            self.outside.reporter.tell(now.clone());
            self.outside.reported = now;
        }
    }

    /// Site permissions are asked through `asker` (the system dialog); without one every
    /// request is refused.
    pub fn with_asker(mut self, asker: Box<dyn Asker>) -> Browser<E> {
        self.outside.asker = asker;
        self
    }

    /// The request the system dialog is asked about now.
    pub fn asking(&self) -> Option<&Pending> {
        self.outside.asking.as_ref()
    }

    /// Takes the system dialog's answer if it came, and what else comes from another thread (the
    /// window loop calls this with every round; [`Browser::pump`] does too). It builds the window
    /// anew, so it waits for the person's hand.
    pub fn answers(&mut self) -> Result<(), AppError> {
        if self.ui.is_busy() {
            return Ok(());
        }
        self.home_step()?;
        self.take_answer()
    }

    /// The window tree.
    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// The window tree, changeable (size, theme, language from the window).
    pub fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// The window's nodes.
    pub fn chrome(&self) -> &Chrome {
        &self.chrome
    }

    /// The model.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// The engine.
    pub fn engine(&self) -> &E {
        &self.engine
    }

    /// The engine, changeable.
    pub fn engine_mut(&mut self) -> &mut E {
        &mut self.engine
    }

    /// What is open above the window.
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// `true` once the last tab was closed (the window closes).
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The view of the window for the current state.
    pub fn view(&self) -> View {
        let tabs = self.state.tabs.list();
        let active = self.state.tabs.active();
        let host = active.and_then(|t| crate::url::host_of(&t.url));
        let settings = &self.state.settings;
        let wanted = host.map_or(settings.protection, |h| settings.protects(&h));
        View {
            tabs: tabs
                .iter()
                .map(|t| TabView {
                    title: t.label(),
                    private: t.private,
                })
                .collect(),
            active: self.state.tabs.active_index(),
            can_back: active.is_some_and(|t| t.can_back || self.home_back(t)),
            can_forward: active.is_some_and(|t| t.can_forward),
            loading: active.is_some_and(|t| t.loading),
            address: active
                .map(|t| crate::url::readable(&t.url))
                .unwrap_or_default(),
            protection: Protection::of(self.engine.filter(), wanted),
            start_page: active.is_none_or(Tab::on_start_page),
            refused: active.and_then(|t| t.refused),
            offer: active.map(|t| self.offer_of(t)).unwrap_or_default(),
            page: active.map(|t| t.engine),
        }
    }

    /// Brings the window in step with the model (rebuilding it when its structure changed)
    /// and the shown page's size in step with the window.
    pub fn refresh(&mut self) -> Result<(), AppError> {
        let view = self.view();
        match self.chrome.update(&mut self.ui, &view)? {
            Anew::Window => {
                self.overlay.forget();
                self.page.size = None;
                self.show_page_frame()?;
                self.ask_again()?;
            }
            Anew::Bars => self.fit_overlay()?,
            Anew::Nothing => {}
        }
        self.make_room()?;
        self.resize_page()?;
        self.show_next_prompt()?;
        self.report_page();
        Ok(())
    }

    /// Opens a tab on the start page after the shown one, if there is room for one more.
    pub fn new_tab(&mut self, private: bool) -> Result<(), AppError> {
        self.opens_tab(private).map(drop)
    }

    /// [`Browser::new_tab`]; `false` when as many are open as the engine keeps: the window says
    /// so. What was to be shown in the new tab is then not loaded in place of the shown page.
    fn opens_tab(&mut self, private: bool) -> Result<bool, AppError> {
        let id = match self.engine.create_tab(private) {
            Err(EngineError::Limit) => {
                self.notify("web.tab.many");
                return Ok(false);
            }
            made => made?,
        };
        if let Some(old) = self.state.tabs.active() {
            self.engine.set_visible(old.engine, false)?;
        }
        self.state.tabs.open(Tab::new(id, private));
        self.engine.set_visible(id, true)?;
        self.refresh()?;
        if let Some(field) = self.chrome.start_search {
            let _ = self.ui.focus(field);
        }
        Ok(true)
    }

    /// Shows tab `index`.
    pub fn select_tab(&mut self, index: usize) -> Result<(), AppError> {
        let old = self.state.tabs.active().map(|t| t.engine);
        if !self.state.tabs.select(index) {
            return Ok(());
        }
        let new = self.state.tabs.active().map(|t| t.engine);
        if old != new {
            if let Some(old) = old {
                self.engine.set_visible(old, false)?;
            }
            if let Some(new) = new {
                self.engine.set_visible(new, true)?;
            }
        }
        self.refresh()
    }

    /// Closes tab `index`; closing the last tab closes the window.
    pub fn close_tab(&mut self, index: usize) -> Result<(), AppError> {
        let Some(tab) = self.state.tabs.close(index) else {
            return Ok(());
        };
        self.engine_tab_gone(tab.engine)?;
        self.close_behind(tab.engine)?;
        if self.state.tabs.is_empty() {
            self.closed = true;
            self.save()?;
            return Ok(());
        }
        if let Some(t) = self.state.tabs.active() {
            self.engine.set_visible(t.engine, true)?;
        }
        if !self.state.tabs.list().iter().any(|t| t.private) {
            self.state.private_permissions = SitePermissions::default();
        }
        self.refresh()
    }

    /// Closes the engine's tab `id` with all it still asks.
    fn engine_tab_gone(&mut self, id: TabId) -> Result<(), AppError> {
        self.page_tab_gone(id)?;
        self.engine.close_tab(id)?;
        self.state.prompts.retain(|p| p.tab != id);
        Ok(())
    }

    /// Writes settings, history and site permissions (nothing without a profile).
    pub fn save(&mut self) -> Result<(), AppError> {
        if let Some(p) = &self.paths {
            self.state.settings.save(&p.settings())?;
            self.state.history.save(&p.history())?;
            self.state.bookmarks.save(&p.bookmarks())?;
            self.state.permissions.save(&p.permissions())?;
            self.state.homes.save(&p.homes())?;
            self.state.unsaved_visits = 0;
        }
        Ok(())
    }

    fn note_visit(&mut self) -> Result<(), AppError> {
        self.state.unsaved_visits += 1;
        if self.state.unsaved_visits >= SAVE_EVERY {
            if let Some(p) = &self.paths {
                self.state.history.save(&p.history())?;
            }
            self.state.unsaved_visits = 0;
        }
        Ok(())
    }

    /// The engine host is gone (it ended or broke the protocol): the window stays and says so
    /// once, with the host's last line of output (why it ended); later calls of the engine fail
    /// and are not shown again. Before 2026-12-15 the error ended the browser, which the launcher
    /// started again on an empty start page – "the page loads again, empty" (G1).
    pub fn engine_lost(&mut self) {
        if self.engine_gone {
            return;
        }
        self.engine_gone = true;
        let why = self.engine.last_words();
        let _ = std::io::Write::write_fmt(
            &mut std::io::stderr(),
            format_args!(
                "ultar-web: engine host gone: {}",
                why.as_deref().unwrap_or("-")
            ),
        );
        let ids: Vec<_> = self.state.tabs.list().iter().map(|t| t.engine).collect();
        for id in ids {
            if let Some(t) = self.state.tabs.by_engine(id) {
                t.loading = false;
                t.crashed = true;
            }
        }
        self.toast_id = self.toast_id.wrapping_add(1);
        let label = match why {
            Some(line) => ultar_ui::widgets::Label::data(&format!(
                "{} – {line}",
                self.ui.translator().t("web.engine-gone")
            )),
            None => ultar_ui::widgets::Label::key("web.engine-gone"),
        };
        let toast =
            ultar_ui::widgets::Toast::new(self.toast_id, ultar_ui::widgets::Tone::Danger, label);
        let _ = self.ui.show_toast(toast);
    }

    /// Whether the engine host is gone ([`Browser::engine_lost`]).
    pub fn is_engine_gone(&self) -> bool {
        self.engine_gone
    }

    /// Shows a short message (toast) with a catalog key.
    pub fn notify(&mut self, key: &str) {
        self.toast_id = self.toast_id.wrapping_add(1);
        let toast = ultar_ui::widgets::Toast::new(
            self.toast_id,
            ultar_ui::widgets::Tone::Info,
            ultar_ui::widgets::Label::key(key),
        );
        let _ = self.ui.show_toast(toast);
    }
}
