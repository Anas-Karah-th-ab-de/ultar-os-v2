//! Tabs, the profile, the search, copying and links.

use super::{OpenError, Tab, Terminal, MAX_TABS};
use crate::find;
use crate::links::Link;
use crate::profile::Scheme;
use ultar_i18n::Arg;
use ultar_textview::Pos;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl Terminal {
    /// Opens a new tab in the home folder and shows it (at most [`MAX_TABS`]).
    pub fn new_tab(&mut self) -> Result<(), UiError> {
        if self.tabs.len() >= MAX_TABS {
            let full = self
                .ui
                .translator()
                .t_args("term.tab.full", &[("count", Arg::Int(MAX_TABS as i64))]);
            self.print([full]);
            return self.draw();
        }
        self.keep_typed();
        let welcome = self.ui.translator().t("term.welcome").into_owned();
        let mut tab = Tab::new(self.home.clone(), welcome);
        // the new tab finds programs where the first one does
        tab.shell.path = self.tabs[self.active].shell.path.clone();
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.leave_view_state();
        self.rebuild()
    }

    /// Closes tab `i` (its program stops); the window closes with the last tab.
    pub fn close_tab(&mut self, i: usize) -> Result<(), UiError> {
        if i >= self.tabs.len() {
            return Ok(());
        }
        // dropping the tab stops its program and the programs it started
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.closed = true;
            let welcome = self.ui.translator().t("term.welcome").into_owned();
            self.tabs.push(Tab::new(self.home.clone(), welcome));
            self.active = 0;
            return Ok(());
        }
        if self.active >= self.tabs.len() || self.active > i {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.leave_view_state();
        self.rebuild()
    }

    /// Shows tab `i`.
    pub fn show_tab(&mut self, i: usize) -> Result<(), UiError> {
        if i >= self.tabs.len() || i == self.active {
            return Ok(());
        }
        self.keep_typed();
        self.active = i;
        self.leave_view_state();
        self.rebuild()
    }

    /// Marks, drags and hits belong to the tab that was shown.
    fn leave_view_state(&mut self) {
        self.selection = None;
        self.drag = None;
        self.finder.hits.clear();
        self.finder.current = None;
        if self.finder.open {
            self.search();
        }
    }

    /// Chooses the profile `scheme` (kept in the data folder).
    pub fn set_profile(&mut self, scheme: Scheme) -> Result<(), UiError> {
        self.profile.scheme = scheme;
        self.save_profile();
        self.draw()
    }

    fn save_profile(&mut self) {
        if let Some(d) = &self.data {
            // a full or read-only data folder only loses the choice for the next window
            let _ = self.profile.save(d);
        }
    }

    pub(super) fn zoom(&mut self, step: Option<bool>) -> Result<(), UiError> {
        let changed = match step {
            Some(up) => self.profile.step(up),
            None => std::mem::replace(&mut self.profile.size, 100) != 100,
        };
        if changed {
            self.save_profile();
            self.draw()?;
        }
        Ok(())
    }

    /// Opens or closes the search row.
    pub fn set_finding(&mut self, open: bool) -> Result<(), UiError> {
        if self.finder.open == open {
            if let (true, Some(f)) = (open, self.nodes.find_field) {
                self.ui.focus(f)?;
            }
            return Ok(());
        }
        self.keep_typed();
        self.finder.open = open;
        if !open {
            self.finder.hits.clear();
            self.finder.current = None;
            self.selection = None;
        }
        self.rebuild()
    }

    /// Searches the shown tab's output for `query` and shows the nearest hit.
    pub fn find(&mut self, query: &str) -> Result<(), UiError> {
        self.finder.query = query.to_owned();
        self.search();
        self.sync_count()?;
        self.draw()
    }

    pub(super) fn search(&mut self) {
        let from = self
            .selection
            .map_or(Pos::new(self.view.first, 0), |(a, _)| a);
        self.finder.hits = find::find_all(&self.tabs[self.active].lines, &self.finder.query);
        self.finder.current = find::nearest(&self.finder.hits, from);
        self.show_hit();
    }

    /// The next (`forward`) or previous hit, round the end.
    pub fn find_step(&mut self, forward: bool) -> Result<(), UiError> {
        let n = self.finder.hits.len();
        if n == 0 {
            return Ok(());
        }
        let i = self.finder.current.unwrap_or(0);
        self.finder.current = Some(if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        });
        self.show_hit();
        self.sync_count()?;
        self.draw()
    }

    /// The shown hit is marked and scrolled into view.
    fn show_hit(&mut self) {
        let Some(&(a, b)) = self.finder.current.and_then(|i| self.finder.hits.get(i)) else {
            self.selection = None;
            return;
        };
        self.selection = Some((a, b));
        let rows = self.rows();
        let tab = &mut self.tabs[self.active];
        if a.line < tab.first || a.line >= tab.first + rows {
            tab.first = a.line.saturating_sub(rows / 2);
            tab.follow = tab.first + rows >= tab.lines.len();
        }
    }

    pub(super) fn sync_count(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.find_count else {
            return Ok(());
        };
        let tr = self.ui.translator();
        let text = match (self.finder.current, self.finder.hits.len()) {
            (_, 0) if self.finder.query.is_empty() => String::new(),
            (_, 0) => tr.t("term.find.none").into_owned(),
            (Some(i), n) => tr.t_args(
                "term.find.count",
                &[("n", Arg::Int(i as i64 + 1)), ("total", Arg::Int(n as i64))],
            ),
            (None, _) => String::new(),
        };
        self.ui.set_label(node, Label::data(&text))
    }

    /// Offers the marked text (Ctrl+Shift+C, Copy); lines end with a line break.
    pub fn copy(&mut self) {
        let Some((a, b)) = self.selection else {
            return;
        };
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let lines = &self.tabs[self.active].lines;
        let mut out = String::new();
        let last = b.line.min(lines.len().saturating_sub(1));
        for (i, line) in lines.iter().enumerate().take(last + 1).skip(a.line) {
            let start = if i == a.line { clamp(line, a.byte) } else { 0 };
            let end = if i == b.line {
                clamp(line, b.byte)
            } else {
                line.len()
            };
            if start < end {
                out.push_str(&line[start..end]);
            }
            if i != b.line {
                out.push('\n');
            }
        }
        if !out.is_empty() {
            self.copied = Some(out);
        }
    }

    /// Opens `link` with the app the system chose; a line says when that is not possible.
    pub fn open_link(&mut self, link: &Link) -> Result<(), UiError> {
        let result = match self.opener.as_mut() {
            Some(o) => o.open(&link.uri),
            None => Err(OpenError::Failed),
        };
        let key = match result {
            Ok(()) => return Ok(()),
            Err(OpenError::NoApp) => "term.link.no_app",
            Err(OpenError::Failed) => "term.link.failed",
        };
        let msg = self
            .ui
            .translator()
            .t_args(key, &[("link", Arg::Str(&link.uri))]);
        self.print([msg]);
        self.draw()
    }
}

/// `byte` moved back onto a character boundary of `line`.
fn clamp(line: &str, byte: usize) -> usize {
    let mut b = byte.min(line.len());
    while !line.is_char_boundary(b) {
        b -= 1;
    }
    b
}
