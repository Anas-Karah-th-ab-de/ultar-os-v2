//! What the library does (`chrome::library`): opened from the submenus "Bookmarks" and
//! "History" of the browser menu. Every change is written at once; a removed bookmark can be
//! brought back from the message that says it is gone.

use super::{AppError, Browser, Overlay};
use crate::chrome::library::{
    self, LibrarySheet, Listed, Page, Shelf, Span, ROW_COPY, ROW_NEW_TAB, ROW_REMOVE, ROW_RENAME,
};
use crate::engine::WebEngine;
use crate::model::history::now_s;
use ultar_i18n::tz::session_offset;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{Label, Toast, Tone};

/// Most pages listed at once; the search finds the others.
pub const MAX_LISTED: usize = 200;
const HOUR: u64 = 3600;
const DAY: i64 = 86_400;

/// The day of `seconds` in the person's zone, counted from 1970.
fn local_day(seconds: u64) -> i64 {
    let s = i64::try_from(seconds).unwrap_or(i64::MAX - DAY);
    (s + i64::from(session_offset(s))).div_euclid(DAY)
}

/// The heading of a visit at `when`.
fn heading(when: u64, now: u64) -> &'static str {
    if when == 0 {
        return "web.library.earlier";
    }
    match local_day(now) - local_day(when) {
        ..=0 => "web.library.today",
        1 => "web.library.yesterday",
        2..=6 => "web.library.week",
        _ => "web.library.earlier",
    }
}

/// The first second that `span` forgets.
fn since(span: Span, now: u64) -> u64 {
    match span {
        Span::Hour => now.saturating_sub(HOUR),
        Span::Today => {
            let s = i64::try_from(now).unwrap_or(0);
            let midnight = local_day(now) * DAY - i64::from(session_offset(s));
            u64::try_from(midnight).unwrap_or(0)
        }
        Span::All => 0,
    }
}

fn name(title: &str, url: &str) -> String {
    match title.trim() {
        "" => crate::url::readable(url),
        title => title.to_owned(),
    }
}

impl<E: WebEngine> Browser<E> {
    /// The pages of `shelf` that match what was typed.
    fn listed(&self, shelf: Shelf, typed: &str) -> Listed {
        let now = now_s();
        let all: Vec<Page> = match shelf {
            Shelf::Bookmarks if typed.trim().is_empty() => {
                let page = |b: &crate::model::bookmarks::Bookmark| (b.url.clone(), b.title.clone());
                let pages = self.state.bookmarks.newest().map(page);
                pages.map(|(url, title)| kept(url, &title)).collect()
            }
            Shelf::Bookmarks => {
                let found = self.state.bookmarks.matching(typed);
                found.map(|b| kept(b.url.clone(), &b.title)).collect()
            }
            Shelf::History => {
                let found = self.state.history.matching(typed);
                let page = |e: &crate::model::history::Entry| Page {
                    url: e.url.clone(),
                    name: name(&e.title, &e.url),
                    heading: Some(heading(e.when, now)),
                };
                found.map(page).collect()
            }
        };
        Listed {
            more: all.len().saturating_sub(MAX_LISTED),
            pages: all.into_iter().take(MAX_LISTED).collect(),
            searched: !typed.trim().is_empty(),
        }
    }

    /// Opens the library at `shelf`.
    pub fn open_library(&mut self, shelf: Shelf) -> Result<(), AppError> {
        self.close_overlay()?;
        let listed = self.listed(shelf, "");
        let sheet = library::open(&mut self.ui, shelf, &listed)?;
        self.overlay = Overlay::Library(sheet);
        Ok(())
    }

    /// Builds the list of the open sheet again (another search, a change); `renaming`: the
    /// bookmark whose name is being changed.
    fn library_list(&mut self, renaming: Option<&str>) -> Result<(), AppError> {
        let Overlay::Library(mut sheet) = self.overlay.clone() else {
            return Ok(());
        };
        let typed = self.ui.text(sheet.search)?.to_owned();
        let listed = self.listed(sheet.shelf, &typed);
        library::fill(&mut self.ui, &mut sheet, &listed, renaming)?;
        self.overlay = Overlay::Library(sheet);
        Ok(())
    }

    /// An action inside the library; `false` when it was not one.
    pub(super) fn library_action(
        &mut self,
        p: &LibrarySheet,
        a: &Action,
    ) -> Result<bool, AppError> {
        match a.kind {
            ActionKind::Selected(n) if a.node == p.tabs => {
                let shelf = Shelf::ALL.get(n).copied().unwrap_or_default();
                self.open_library(shelf)?;
            }
            ActionKind::TextChanged if a.node == p.search => self.library_list(None)?,
            // Enter in the search: the first page found
            ActionKind::Submitted if a.node == p.search => {
                if let Some(row) = p.rows.first() {
                    self.leave_library_for(&row.url)?;
                }
            }
            ActionKind::Submitted => return self.library_rename(p, a.node),
            ActionKind::MiddleClicked => {
                let Some(row) = p.rows.iter().find(|r| r.open == a.node) else {
                    return Ok(false);
                };
                self.library_in_new_tab(&row.url)?;
            }
            ActionKind::Activated => return self.library_click(p, a.node),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn library_click(&mut self, p: &LibrarySheet, node: NodeId) -> Result<bool, AppError> {
        if node == p.close {
            self.close_overlay()?;
        } else if let Some(row) = p.rows.iter().find(|r| r.open == node) {
            self.leave_library_for(&row.url)?;
        } else if let Some(row) = p.rows.iter().find(|r| r.menu == node) {
            let _ = self.ui.open_menu(row.menu, library::row_menu(p.shelf));
        } else if p.forget.is_some_and(|(_, button)| button == node) {
            let span = p
                .forget
                .and_then(|(choice, _)| self.ui.selected(choice).ok());
            let span = Span::ALL
                .get(span.unwrap_or(0))
                .copied()
                .unwrap_or_default();
            self.state.history.forget_since(since(span, now_s()));
            self.save()?;
            self.library_list(None)?;
        } else {
            return self.library_rename(p, node);
        }
        Ok(true)
    }

    /// "Save", Enter in the name, or "Cancel" while a name is changed.
    fn library_rename(&mut self, p: &LibrarySheet, node: NodeId) -> Result<bool, AppError> {
        let Some(r) = &p.renaming else {
            return Ok(false);
        };
        if node == r.save || node == r.field {
            let title = self.ui.text(r.field)?.to_owned();
            self.state.bookmarks.rename(&r.url, &title);
            self.save()?;
        } else if node != r.cancel {
            return Ok(false);
        }
        let url = r.url.clone();
        self.library_list(None)?;
        self.focus_row(&url);
        Ok(true)
    }

    fn leave_library_for(&mut self, url: &str) -> Result<(), AppError> {
        self.close_overlay()?;
        self.load(url)
    }

    fn library_in_new_tab(&mut self, url: &str) -> Result<(), AppError> {
        self.close_overlay()?;
        match self.opens_tab(false)? {
            true => self.load(url),
            false => Ok(()),
        }
    }

    /// Item `id` of the menu of a row (its button, or a secondary click on the page) was
    /// chosen; `false`: `node` is no row.
    pub(super) fn library_chosen(&mut self, node: NodeId, id: u32) -> Result<bool, AppError> {
        let Overlay::Library(p) = &self.overlay else {
            return Ok(false);
        };
        let shelf = p.shelf;
        let mut rows = p.rows.iter();
        let Some(row) = rows.find(|r| r.open == node || r.menu == node) else {
            return Ok(false);
        };
        let url = row.url.clone();
        match id {
            ROW_NEW_TAB => self.library_in_new_tab(&url)?,
            ROW_COPY => {
                self.copy_address(&url);
                self.notify("web.library.copied");
            }
            ROW_RENAME => self.library_list(Some(&url))?,
            ROW_REMOVE => self.library_remove(shelf, &url)?,
            _ => {}
        }
        Ok(true)
    }

    fn library_remove(&mut self, shelf: Shelf, url: &str) -> Result<(), AppError> {
        let next = self.neighbour(url);
        match shelf {
            Shelf::History => {
                self.state.history.remove(url);
            }
            Shelf::Bookmarks => {
                if self.state.bookmarks.remove(url) {
                    self.toast_id = self.toast_id.wrapping_add(1);
                    let gone = Label::key("web.library.removed");
                    let toast = Toast::new(self.toast_id, Tone::Info, gone);
                    let toast = toast.action(Label::key("web.library.undo"));
                    self.ui.show_toast(toast)?;
                }
            }
        }
        self.save()?;
        self.library_list(None)?;
        if let Some(url) = next {
            self.focus_row(&url);
        }
        Ok(())
    }

    /// The bookmark removed last comes back (the button of the message).
    pub(super) fn undo_removed(&mut self) -> Result<(), AppError> {
        if self.state.bookmarks.undo_remove() {
            self.save()?;
            self.library_list(None)?;
        }
        Ok(())
    }

    /// The address of the row after that of `url`, else before it: where the keyboard goes on.
    fn neighbour(&self, url: &str) -> Option<String> {
        let Overlay::Library(p) = &self.overlay else {
            return None;
        };
        let at = p.rows.iter().position(|r| r.url == url)?;
        let next = p
            .rows
            .get(at + 1)
            .or_else(|| p.rows.get(at.checked_sub(1)?));
        next.map(|r| r.url.clone())
    }

    fn focus_row(&mut self, url: &str) {
        let Overlay::Library(p) = &self.overlay else {
            return;
        };
        if let Some(row) = p.rows.iter().find(|r| r.url == url) {
            let _ = self.ui.focus(row.open);
        }
    }
}

fn kept(url: String, title: &str) -> Page {
    Page {
        name: name(title, &url),
        url,
        heading: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visit_stands_under_its_day_and_a_span_begins_where_it_says() {
        // 24.12.2026 10:00 UTC; without ULTAR_ZONE the day is UTC's
        let now = 1_798_106_400;
        assert_eq!(heading(now - 60, now), "web.library.today");
        assert_eq!(heading(now - 11 * HOUR, now), "web.library.yesterday");
        assert_eq!(heading(now - 3 * 24 * HOUR, now), "web.library.week");
        assert_eq!(heading(now - 30 * 24 * HOUR, now), "web.library.earlier");
        assert_eq!(heading(0, now), "web.library.earlier");
        assert_eq!(since(Span::Hour, now), now - HOUR);
        assert_eq!(since(Span::Today, now), now - 10 * HOUR);
        assert_eq!(since(Span::All, now), 0);
    }
}
