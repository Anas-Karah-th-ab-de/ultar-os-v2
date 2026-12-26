//! The lists of pages: the submenus "History" and "Bookmarks" of the browser menu (board
//! BrowserMenu; Ctrl+H and Ctrl+Shift+O open them on their own) and the suggestions under the
//! address field. A menu keeps the addresses it showed ([`Browser::offered`]): a page that
//! goes on loading behind it moves the history, and a click must open what was read.

use super::actions::SUGGESTION_BASE;
use super::{AppError, Browser};
use crate::chrome::panels::{
    Places, MENU_ALL_BOOKMARKS, MENU_ALL_HISTORY, MENU_BOOKMARK, MENU_HISTORY_CLEAR,
};
use crate::engine::WebEngine;
use crate::model::history::MAX_SUGGESTIONS;
use ultar_ui::widgets::{Label, Menu, MenuItem, MAX_MENU_ITEMS};

/// Most pages of one submenu: its own two commands fit beside them.
const MAX_LISTED: usize = MAX_MENU_ITEMS - 2;
/// Longest name of a page in a menu, in characters.
const MAX_NAME: usize = 48;

/// The name of a page in a menu: its title, without one its address.
fn name(title: &str, url: &str) -> Label {
    let shown = match title.trim() {
        "" => crate::url::readable(url),
        title => title.to_owned(),
    };
    let mut short: String = shown.chars().take(MAX_NAME).collect();
    if short.len() < shown.len() {
        short.push('…');
    }
    Label::data(&short)
}

impl<E: WebEngine> Browser<E> {
    /// The address of the shown page, if it can be kept.
    fn shown_page(&self) -> Option<(String, String)> {
        let tab = self.state.tabs.active().filter(|t| t.shows_page())?;
        crate::url::host_of(&tab.url)?;
        Some((tab.url.clone(), tab.title.clone()))
    }

    fn offer(&mut self, url: &str) -> u32 {
        self.offered.push(url.to_owned());
        SUGGESTION_BASE + self.offered.len() as u32 - 1
    }

    fn history_menu(&mut self) -> Menu {
        let recent = self.state.history.recent().take(MAX_LISTED);
        let recent: Vec<_> = recent.cloned().collect();
        if recent.is_empty() {
            let none = Label::key("web.menu.history_empty");
            return Menu::new(vec![MenuItem::new(0, none).disabled()]);
        }
        let mut items = Vec::new();
        for e in &recent {
            items.push(MenuItem::new(self.offer(&e.url), name(&e.title, &e.url)));
        }
        let all = MenuItem::new(MENU_ALL_HISTORY, Label::key("web.menu.history_all"));
        items.push(all.separated());
        let clear = MenuItem::new(MENU_HISTORY_CLEAR, Label::key("web.settings.clear"));
        items.push(clear);
        Menu::new(items)
    }

    fn bookmarks_menu(&mut self) -> Menu {
        let page = self.shown_page();
        let kept = page
            .as_ref()
            .is_some_and(|(url, _)| self.state.bookmarks.has(url));
        let key = if kept {
            "web.menu.bookmark_remove"
        } else {
            "web.menu.bookmark_add"
        };
        let mut this = MenuItem::new(MENU_BOOKMARK, Label::key(key));
        if page.is_none() {
            this = this.disabled();
        }
        let mut all = MenuItem::new(MENU_ALL_BOOKMARKS, Label::key("web.menu.bookmarks_all"));
        if self.state.bookmarks.newest().next().is_none() {
            all = all.disabled();
        }
        let mut items = vec![this, all];
        let list = self.state.bookmarks.newest().take(MAX_LISTED);
        let list: Vec<_> = list.cloned().collect();
        for (n, b) in list.iter().enumerate() {
            let item = MenuItem::new(self.offer(&b.url), name(&b.title, &b.url));
            items.push(if n == 0 { item.separated() } else { item });
        }
        Menu::new(items)
    }

    /// The submenus for the browser menu that opens now.
    pub(super) fn places(&mut self) -> Places {
        self.offered.clear();
        Places {
            history: self.history_menu(),
            bookmarks: self.bookmarks_menu(),
        }
    }

    /// Ctrl+H: the pages visited last, below the menu button.
    pub fn open_history(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        self.whole_bar()?;
        self.offered.clear();
        let menu = self.history_menu();
        let _ = self.ui.open_menu(self.chrome.menu, menu);
        Ok(())
    }

    /// Ctrl+Shift+O: the bookmarks, below the menu button.
    pub fn open_bookmarks(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        self.whole_bar()?;
        self.offered.clear();
        let menu = self.bookmarks_menu();
        let _ = self.ui.open_menu(self.chrome.menu, menu);
        Ok(())
    }

    /// Keeps the shown page, or stops keeping it; written at once.
    pub(super) fn toggle_bookmark(&mut self) -> Result<(), AppError> {
        let Some((url, title)) = self.shown_page() else {
            return Ok(());
        };
        if !self.state.bookmarks.remove(&url) {
            self.state.bookmarks.add(&url, &title);
        }
        self.save()
    }

    /// Forgets every visited page (the bookmarks stay); written at once.
    pub(super) fn clear_history(&mut self) -> Result<(), AppError> {
        self.state.history.clear();
        self.notify("web.settings.clear");
        self.save()
    }

    /// What the address field suggests for `typed`: bookmarks first, then visited pages.
    pub(super) fn suggestions(&self, typed: &str) -> Vec<String> {
        let kept = self.state.bookmarks.matching(typed).map(|b| &b.url);
        let mut out: Vec<String> = kept.take(MAX_SUGGESTIONS).cloned().collect();
        for e in self.state.history.suggest(typed) {
            if out.len() < MAX_SUGGESTIONS && !out.contains(&e.url) {
                out.push(e.url.clone());
            }
        }
        out
    }
}
