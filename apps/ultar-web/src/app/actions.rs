//! The clicks of the window (docs/referenz/CLICKS.md, `browser.*`) and of the browser menu.

use super::{AppError, Browser};
use crate::chrome::library::Shelf;
use crate::chrome::panels::{
    self, Moves, MENU_ALL_BOOKMARKS, MENU_ALL_HISTORY, MENU_BOOKMARK, MENU_DOWNLOADS, MENU_FORWARD,
    MENU_HISTORY_CLEAR, MENU_NEW_TAB, MENU_PASSWORDS, MENU_PRIVATE, MENU_RELOAD, MENU_SETTINGS,
    MENU_SITE, MENU_ZOOM_IN, MENU_ZOOM_OUT, MENU_ZOOM_RESET,
};
use crate::chrome::Act;
use crate::engine::WebEngine;
use crate::model::tabs::{Asked, By, Tab};
use crate::privacy::gate::sites::Why;
use crate::privacy::guard::{self, Blocked};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// Menu ids of address suggestions start here.
pub(super) const SUGGESTION_BASE: u32 = 100;
/// The empty page the engine shows behind an address that is not opened.
pub(super) const NOTHING: &str = "about:blank";

impl<E: WebEngine> Browser<E> {
    /// Handles the actions of one UI event.
    pub fn handle_actions(&mut self, actions: &[Action]) -> Result<(), AppError> {
        for action in actions {
            if self.closed {
                break;
            }
            match action.kind {
                ActionKind::MenuChosen(id) => {
                    if !self.library_chosen(action.node, id)? {
                        self.menu_chosen(id)?;
                    }
                    continue;
                }
                // the only message with a button: a bookmark was removed
                ActionKind::ToastAction(_) => {
                    self.undo_removed()?;
                    continue;
                }
                _ => {}
            }
            if self.page_action(action)? {
                continue;
            }
            if self.overlay_action(action)? {
                continue;
            }
            if let Some(act) = self.chrome.act(action.node) {
                self.act(act, action.kind)?;
            }
        }
        Ok(())
    }

    fn act(&mut self, act: Act, kind: ActionKind) -> Result<(), AppError> {
        match (act, kind) {
            (Act::Tab(i), ActionKind::Activated) => self.select_tab(i)?,
            (Act::Tab(i), ActionKind::MiddleClicked)
            | (Act::TabClose(i), ActionKind::Activated) => self.close_tab(i)?,
            (Act::AllTabs, ActionKind::Activated) => self.open_tabs()?,
            (Act::NewTab, ActionKind::Activated) => self.new_tab(false)?,
            (Act::Back, ActionKind::Activated) => self.history_step(true)?,
            (Act::Forward, ActionKind::Activated) => self.history_step(false)?,
            (Act::Reload, ActionKind::Activated) => self.reload_or_stop()?,
            (Act::Address | Act::StartSearch, ActionKind::Submitted) => {
                let Some(node) = self.chrome.node(act) else {
                    return Ok(());
                };
                let text = self.ui.text(node)?.to_string();
                self.open_typed(&text, node)?;
            }
            (Act::Address, ActionKind::TextChanged) => {
                let _ = self.ui.set_error(self.chrome.address, None);
            }
            (Act::Shield, ActionKind::Activated) => self.open_shield()?,
            (Act::Downloads, ActionKind::Activated) => self.open_downloads()?,
            (Act::Menu, ActionKind::Activated) => self.toggle_menu()?,
            (Act::OpenHome | Act::OpenOutside, ActionKind::Activated) => self.open_refused()?,
            (Act::OpenAddress, ActionKind::Activated) => self.open_address()?,
            (Act::LeaveRefused, ActionKind::Activated) => self.leave_refused()?,
            _ => {}
        }
        Ok(())
    }

    /// Reload, or stop while the page loads (`browser.reload`). On the start page (nothing
    /// to load) it is a fresh start page: its field emptied, the caret in it.
    pub fn reload_or_stop(&mut self) -> Result<(), AppError> {
        let Some(tab) = self
            .state
            .tabs
            .active()
            .filter(|t| !t.on_start_page())
            .cloned()
        else {
            if let Some(field) = self.chrome.start_search {
                self.ui.set_text(field, "")?;
                let _ = self.ui.set_error(field, None);
                // (not while something is open above it)
                let _ = self.ui.focus(field);
            }
            return Ok(());
        };
        if tab.refused.is_some() {
            // an address that is refused as it stands stays so; a site may answer now or show
            // another certificate, and so may a device in the home network
            let again = matches!(tab.refused, Some(Why::Unreachable | Why::Certificate(_)));
            return match guard::check(&tab.url) {
                Err(Blocked::Local) if !again => self.refresh(),
                _ => self.load_for(&tab.url, tab.asked.by),
            };
        }
        if tab.loading {
            self.engine.stop(tab.engine)?;
        } else {
            self.reload()?;
        }
        Ok(())
    }

    /// Loads the page of the shown tab again, from its site.
    pub(super) fn reload(&mut self) -> Result<(), AppError> {
        if let Some(tab) = self.state.tabs.active_mut() {
            tab.asked = Asked {
                by: tab.asked.by,
                ..Asked::now(true)
            };
            let id = tab.engine;
            self.engine.reload(id)?;
        }
        Ok(())
    }

    /// Opens typed text in the shown tab (address or search); a refused input is shown as
    /// the field's error.
    pub fn open_typed(&mut self, text: &str, field: ultar_ui::ui::NodeId) -> Result<(), AppError> {
        let by = match text.contains("://") {
            true => By::Person,
            false => By::PersonByName,
        };
        self.open_text(text, field, by)
    }

    fn open_text(
        &mut self,
        text: &str,
        field: ultar_ui::ui::NodeId,
        by: By,
    ) -> Result<(), AppError> {
        match crate::url::resolve(text, self.state.settings.search) {
            Ok(target) => {
                let _ = self.ui.set_error(field, None);
                self.load_for(&target.url, by)
            }
            Err(e) => {
                self.ui.set_error(field, Some(Label::key(e.key())))?;
                Ok(())
            }
        }
    }

    /// An address another app opened with the browser while it runs (OFFEN-PLAN 2.7): it gets a
    /// tab of its own, the open pages stay as they are. A web scheme with nothing behind it is
    /// the wish for another window: a new tab on the start page.
    pub fn arrived(&mut self, address: &str) -> Result<(), AppError> {
        let opened = self.opens_tab(false)?;
        let bare = |scheme| {
            let rest = address.strip_prefix(scheme);
            rest.is_some_and(|rest: &str| rest.trim_matches('/').is_empty())
        };
        if !opened || bare("https:") || bare("http:") {
            return Ok(());
        }
        let field = self.chrome.address;
        self.open_text(address, field, By::Page)
    }

    /// Loads a checked address the person chose in the shown tab.
    pub fn load(&mut self, url: &str) -> Result<(), AppError> {
        self.load_for(url, By::Person)
    }

    /// Loads a checked address in the shown tab, as `by` wants it.
    pub(super) fn load_for(&mut self, url: &str, by: By) -> Result<(), AppError> {
        let stays = self.stays_home(url);
        if !stays {
            self.leave_home()?;
        }
        let Some(tab) = self.state.tabs.active_mut() else {
            return Ok(());
        };
        let id = tab.engine;
        let before = std::mem::replace(&mut tab.url, url.to_string());
        tab.title.clear();
        tab.crashed = false;
        tab.asked = Asked {
            by,
            ..Asked::now(false)
        };
        tab.refused = None;
        if guard::check(url) == Err(Blocked::Local) && !stays {
            return self.refuse(before == NOTHING);
        }
        let protects = crate::url::host_of(url).map_or(self.state.settings.protection, |h| {
            self.state.settings.protects(&h)
        });
        self.engine.set_protection(id, protects)?;
        self.engine.load(id, url)?;
        self.refresh()?;
        if let Some(page) = self.chrome.page {
            let _ = self.ui.focus(page);
        }
        self.make_room()
    }

    /// The address of the shown tab lies on this device or in the home network. The engine's way
    /// out would refuse it as well, but without a word: the window says so itself (board
    /// BrowserRefused), and the page that was there before ends, unless it has (`ended`). An
    /// address in the home network that the person allowed before is opened.
    fn refuse(&mut self, ended: bool) -> Result<(), AppError> {
        let url = self.state.tabs.active().map(|t| t.url.clone());
        let why = self.why_local(&url.unwrap_or_default());
        let Some(tab) = self.state.tabs.active_mut() else {
            return Ok(());
        };
        tab.refuse(why);
        let id = tab.engine;
        if self.engine.unable().is_none() && !ended {
            self.engine.load(id, NOTHING)?;
        }
        self.refused_home(id)?;
        self.refresh()?;
        let shown = self.state.tabs.active();
        if shown.is_some_and(|t| t.refused.is_some()) {
            // (in a compact window the typing would go on, and a phone's keyboard cover the card)
            self.whole_bar()?;
            let _ = self.ui.focus(match self.chrome.is_compact() {
                true => self.chrome.menu,
                false => self.chrome.address,
            });
        }
        self.make_room()
    }

    /// Opens the browser menu below the menu button at the end of the toolbar (board
    /// BrowserMenu).
    pub fn open_menu(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        self.whole_bar()?;
        let tab = self.state.tabs.active();
        let on_page = tab.is_some_and(Tab::shows_page);
        let zoom = tab.map_or(100, |t| t.zoom);
        let moves = Moves {
            forward: tab.is_some_and(|t| t.can_forward),
            reload: tab.is_some_and(|t| !t.on_start_page()),
            loading: tab.is_some_and(|t| t.loading),
        };
        let moves = self.chrome.is_compact().then_some(moves);
        let places = self.places();
        let menu = panels::menu(self.ui.translator(), on_page, zoom, places, moves);
        // (not above a question of the page)
        let _ = self.ui.open_menu(self.chrome.menu, menu);
        Ok(())
    }

    /// The menu button: opens the menu, a second click closes it (`browser.menu`).
    pub fn toggle_menu(&mut self) -> Result<(), AppError> {
        if self.ui.menu_owner() == Some(self.chrome.menu) {
            self.ui.close_menu();
            return Ok(());
        }
        self.open_menu()
    }

    /// The zoom of the shown page one step (10 %) smaller or larger, or back to 100 %
    /// (`None`; Ctrl+0); kept per tab (`browser.zoom`).
    pub fn zoom(&mut self, larger: Option<bool>) -> Result<(), AppError> {
        let Some(tab) = self.state.tabs.active_mut().filter(|t| t.shows_page()) else {
            return Ok(());
        };
        let percent = match larger {
            None => 100,
            Some(true) => tab.zoom.saturating_add(10),
            Some(false) => tab.zoom.saturating_sub(10),
        }
        .clamp(crate::ipc::ZOOM_MIN, crate::ipc::ZOOM_MAX);
        if percent == tab.zoom {
            return Ok(());
        }
        tab.zoom = percent;
        let id = tab.engine;
        self.engine.set_zoom(id, percent)?;
        Ok(())
    }

    /// Opens the suggestions from bookmarks and history for the typed address under the field.
    pub fn open_suggestions(&mut self) -> Result<bool, AppError> {
        let typed = self.ui.text(self.chrome.address)?.to_string();
        let found = self.suggestions(&typed);
        if found.is_empty() {
            return Ok(false);
        }
        let item = |(i, url): (usize, &String)| {
            MenuItem::new(SUGGESTION_BASE + i as u32, Label::data(url))
        };
        let items: Vec<MenuItem> = found.iter().enumerate().map(item).collect();
        self.offered = found;
        let menu = Menu::new(items);
        Ok(self.ui.open_menu(self.chrome.address, menu).is_ok())
    }

    fn menu_chosen(&mut self, id: u32) -> Result<(), AppError> {
        match id {
            MENU_FORWARD => self.history_step(false),
            MENU_RELOAD => self.reload_or_stop(),
            MENU_NEW_TAB => self.new_tab(false),
            MENU_PRIVATE => self.new_tab(true),
            MENU_DOWNLOADS => self.open_downloads(),
            MENU_SITE => self.open_shield(),
            MENU_SETTINGS => self.open_settings(),
            MENU_PASSWORDS => self.open_vault(),
            id if id >= super::page_context::CONTEXT_BASE => self.context_chosen(id),
            MENU_HISTORY_CLEAR => self.clear_history(),
            MENU_BOOKMARK => self.toggle_bookmark(),
            MENU_ALL_HISTORY => self.open_library(Shelf::History),
            MENU_ALL_BOOKMARKS => self.open_library(Shelf::Bookmarks),
            MENU_ZOOM_OUT => self.zoom(Some(false)),
            MENU_ZOOM_RESET => self.zoom(None),
            MENU_ZOOM_IN => self.zoom(Some(true)),
            id if id >= SUGGESTION_BASE => {
                match self.offered.get((id - SUGGESTION_BASE) as usize).cloned() {
                    Some(url) => self.load(&url),
                    None => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }
}
