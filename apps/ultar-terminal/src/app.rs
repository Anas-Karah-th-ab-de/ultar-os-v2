//! The terminal window: tabs (each its own shell, output and program), the tab row with
//! Search, the profile and a new tab, the search row, the output as a picture (newest lines
//! at the bottom, Arabic lines from the right) and the prompt with the command line and
//! Run / Stop.
//!
//! Keys: Up and Down walk the history, Page Up/Down and the wheel scroll the output, Ctrl+C
//! stops the running program (with every program it started: they share its process group),
//! Ctrl+L clears the screen, Ctrl+Shift+T / Ctrl+Shift+W open and close a tab, Ctrl+Tab and
//! Ctrl+Page Down / Page Up switch tabs, Ctrl+Shift+F searches, Ctrl+Shift+C copies the text
//! marked in the output, Ctrl+= / Ctrl+- / Ctrl+0 change the text size. Dragging over the
//! output marks text; Ctrl+click on a link opens it with the app the system chose.

use crate::profile::Profile;
use crate::run::{Event as RunEvent, Running};
use crate::shell::{Next, Shell};
use std::path::PathBuf;
use ultar_i18n::Arg;
use ultar_textview::{Marks, Pos, TextView, ViewError};
use ultar_ui::ui::{NodeId, Rebuild, Ui, UiError};

mod build;
mod input;
mod tabs;

/// Most output lines kept per tab (older ones are dropped).
pub const MAX_LINES: usize = 10_000;
/// Most tabs in one window (each holds up to [`MAX_LINES`] lines and a program).
pub const MAX_TABS: usize = 8;

/// Why a link did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// No app of the system opens this kind of link.
    NoApp,
    /// The system did not answer or refused.
    Failed,
}

/// Opens a link with the app the system chose for it (the launcher; the terminal itself
/// opens nothing).
pub trait Opener {
    fn open(&mut self, uri: &str) -> Result<(), OpenError>;
}

/// One tab: a shell with its folder and history, its output, its program.
pub struct Tab {
    /// The shell (folder, history).
    pub shell: Shell,
    /// The output lines.
    pub lines: Vec<String>,
    running: Option<Running>,
    /// Place in the history while walking it with Up/Down.
    walk: Option<usize>,
    /// The view follows new output (not while the user scrolled up).
    follow: bool,
    /// First visible line while the tab is not shown.
    first: usize,
    /// The command typed but not run (kept while another tab is shown).
    typed: String,
}

impl Tab {
    fn new(home: PathBuf, welcome: String) -> Tab {
        Tab {
            shell: Shell::new(home),
            lines: vec![welcome],
            running: None,
            walk: None,
            follow: true,
            first: 0,
            typed: String::new(),
        }
    }

    /// Adds lines to the output (the oldest go beyond [`MAX_LINES`]).
    fn print(&mut self, lines: impl IntoIterator<Item = String>) {
        self.lines.extend(lines);
        if self.lines.len() > MAX_LINES {
            let extra = self.lines.len() - MAX_LINES;
            self.lines.drain(..extra);
            self.first = self.first.saturating_sub(extra);
        }
    }

    /// The tab's name in the tab row: its number and its folder (or program).
    fn title(&self, n: usize) -> String {
        let folder = self
            .shell
            .cwd
            .file_name()
            .map_or_else(|| "/".to_owned(), |f| f.to_string_lossy().into_owned());
        let busy = if self.running.is_some() { " ●" } else { "" };
        format!("{n} {folder}{busy}")
    }
}

#[derive(Default)]
struct Nodes {
    tabs: Option<NodeId>,
    new_tab: Option<NodeId>,
    find_open: Option<NodeId>,
    copy: Option<NodeId>,
    profile: Option<NodeId>,
    find_field: Option<NodeId>,
    find_prev: Option<NodeId>,
    find_next: Option<NodeId>,
    find_count: Option<NodeId>,
    find_close: Option<NodeId>,
    output: Option<NodeId>,
    prompt: Option<NodeId>,
    field: Option<NodeId>,
    run: Option<NodeId>,
}

/// The search over the shown tab's output.
#[derive(Default)]
struct Finder {
    open: bool,
    query: String,
    hits: Vec<(Pos, Pos)>,
    current: Option<usize>,
}

/// The terminal: its tabs and what the window shows of the active one.
pub struct Terminal {
    /// The widget tree (the window draws it).
    pub ui: Ui,
    tabs: Vec<Tab>,
    active: usize,
    home: PathBuf,
    view: TextView,
    nodes: Nodes,
    profile: Profile,
    /// The app's data folder (the profile is kept there); `None`: not kept.
    data: Option<PathBuf>,
    finder: Finder,
    /// Text marked in the output of the shown tab.
    selection: Option<(Pos, Pos)>,
    /// A drag over the output: where it started and whether it moved.
    drag: Option<(Pos, bool)>,
    opener: Option<Box<dyn Opener>>,
    copied: Option<String>,
    closed: bool,
    /// A program ended: the window is to be built anew.
    late: Rebuild,
}

impl Terminal {
    /// A terminal over `ui` with one tab, starting in `home`.
    pub fn new(ui: Ui, home: PathBuf) -> Result<Terminal, ViewError> {
        Terminal::with_data(ui, home, None)
    }

    /// A terminal that keeps its profile in `data` (the app's data folder).
    pub fn with_data(ui: Ui, home: PathBuf, data: Option<PathBuf>) -> Result<Terminal, ViewError> {
        let view = TextView::new(*ui.env(), true)?;
        let profile = data.as_deref().map(Profile::load).unwrap_or_default();
        let welcome = ui.translator().t("term.welcome").into_owned();
        let mut t = Terminal {
            ui,
            tabs: vec![Tab::new(home.clone(), welcome)],
            active: 0,
            home,
            view,
            nodes: Nodes::default(),
            profile,
            data,
            finder: Finder::default(),
            selection: None,
            drag: None,
            opener: None,
            copied: None,
            closed: false,
            late: Rebuild::default(),
        };
        t.rebuild().map_err(|e| ViewError(format!("{e:?}")))?;
        Ok(t)
    }

    /// Links open through `opener` (without one, Ctrl+click says that nothing opens links).
    pub fn set_opener(&mut self, opener: Box<dyn Opener>) {
        self.opener = Some(opener);
    }

    /// `true` once the last tab was closed (`exit`, Ctrl+Shift+W).
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// `true` while a program runs in the shown tab.
    pub fn busy(&self) -> bool {
        self.tab().running.is_some()
    }

    /// `true` while the search row is open (Escape closes it).
    pub fn finding(&self) -> bool {
        self.finder.open
    }

    /// The shown tab.
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub(super) fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// The shell of the shown tab.
    pub fn shell(&self) -> &Shell {
        &self.tab().shell
    }

    /// The shell of the shown tab, to change (tests set its program path).
    pub fn shell_mut(&mut self) -> &mut Shell {
        &mut self.tab_mut().shell
    }

    /// The output lines of the shown tab.
    pub fn lines(&self) -> &[String] {
        &self.tab().lines
    }

    /// Number of tabs and the shown one.
    pub fn tabs(&self) -> (usize, usize) {
        (self.tabs.len(), self.active)
    }

    /// The profile in use.
    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// The text marked in the output.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.selection
    }

    /// The number of hits and the shown one (from 0) of the open search.
    pub fn hits(&self) -> (usize, Option<usize>) {
        (self.finder.hits.len(), self.finder.current)
    }

    /// Text to offer on the clipboard (Ctrl+Shift+C, Copy), once.
    pub fn take_copy(&mut self) -> Option<String> {
        self.copied.take()
    }

    /// Builds the whole tree (also after a size change); the typed command is kept.
    /// Keeps the command typed in the shown tab's field (before the tree or the tab changes).
    pub(super) fn keep_typed(&mut self) {
        if let Some(text) = self.nodes.field.and_then(|f| self.ui.text(f).ok()) {
            let text = text.to_owned();
            self.tab_mut().typed = text;
        }
    }

    pub(super) fn output_env(&self) -> ultar_ui::paint::PaintEnv {
        self.profile.env(*self.ui.env())
    }

    pub(super) fn rows(&mut self) -> usize {
        self.view.set_env(self.output_env());
        self.size().map_or(1, |(_, h)| self.view.rows(h))
    }

    pub(super) fn size(&mut self) -> Option<(u32, u32)> {
        self.ui.layout();
        let rect = self.ui.rect(self.nodes.output?)?;
        let s = self.ui.env().scale;
        let (w, h) = ((rect.w * s).round(), (rect.h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// Draws the visible output.
    pub fn draw(&mut self) -> Result<(), UiError> {
        let (Some(node), Some((w, h))) = (self.nodes.output, self.size()) else {
            return Ok(());
        };
        self.view.set_env(self.output_env());
        let rows = self.view.rows(h);
        let tab = &mut self.tabs[self.active];
        if tab.follow {
            self.view.first = tab.lines.len().saturating_sub(rows);
        } else {
            self.view.first = tab.first.min(tab.lines.len().saturating_sub(1));
        }
        tab.first = self.view.first;
        let marks = Marks {
            caret: None,
            selection: self.selection,
        };
        let frame = self
            .view
            .render(w, h, &tab.lines, &marks)
            .map_err(|_| UiError::InvalidSize)?;
        let said = self.view.said((w, h), &tab.lines, &marks);
        self.ui.set_picture_text(node, Some(said))?;
        self.ui.set_picture(node, frame)
    }

    /// Adds lines to the shown tab's output.
    pub fn print(&mut self, lines: impl IntoIterator<Item = String>) {
        self.tab_mut().print(lines);
    }

    /// Runs `line` as typed into the command line of the shown tab.
    pub fn submit(&mut self, line: &str) -> Result<(), UiError> {
        if self.busy() {
            let busy = self.ui.translator().t("term.busy").into_owned();
            self.print([busy]);
            return self.draw();
        }
        let tr = self.ui.translator();
        let tab = &mut self.tabs[self.active];
        tab.walk = None;
        tab.follow = true;
        let echo = format!("{} {line}", tab.shell.prompt());
        tab.print([echo]);
        let mut out = Vec::new();
        let next = tab.shell.run(line, tr, &mut out);
        tab.print(out);
        tab.typed.clear();
        match next {
            Next::Done => {}
            Next::Clear => tab.lines.clear(),
            Next::Exit => return self.close_tab(self.active),
            Next::Program(program, args) => match Running::start(&program, &args, &tab.shell.cwd) {
                Ok(r) => tab.running = Some(r),
                Err(e) => {
                    let name = program.display().to_string();
                    let msg = tr.t_args(
                        "term.start_failed",
                        &[
                            ("name", Arg::Str(&name)),
                            ("reason", Arg::Str(&e.to_string())),
                        ],
                    );
                    tab.print([msg]);
                }
            },
        }
        self.selection = None;
        if let Some(f) = self.nodes.field {
            self.ui.set_text(f, "")?;
        }
        self.rebuild()
    }

    /// Takes the output of every tab's program; `true` when something changed. The output goes on
    /// while something is held, what the end of a program changes in the window waits.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        let tr = self.ui.translator();
        let mut changed_shown = false;
        let mut ended_any = false;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let Some(r) = tab.running.as_mut() else {
                continue;
            };
            let events = r.poll();
            if events.is_empty() {
                continue;
            }
            let mut ended = None;
            let mut lines = Vec::new();
            for e in events {
                match e {
                    RunEvent::Line(l) => lines.push(l),
                    RunEvent::Ended(code) => ended = Some(code),
                }
            }
            tab.print(lines);
            if let Some(code) = ended {
                tab.running = None;
                let msg = match code {
                    Some(0) => None,
                    Some(c) => Some(tr.t_args("term.exit_code", &[("code", Arg::Int(c.into()))])),
                    None => Some(tr.t("term.stopped").into_owned()),
                };
                tab.print(msg);
                ended_any = true;
            }
            changed_shown |= i == self.active;
        }
        self.late.want_if(ended_any);
        let built = self.late.take(&self.ui);
        if built {
            self.rebuild()?;
        } else if changed_shown {
            self.draw()?;
        }
        Ok(changed_shown || built)
    }

    /// Stops the shown tab's program (Ctrl+C, Stop) with the programs it started.
    pub fn stop(&mut self) {
        if let Some(r) = self.tab_mut().running.as_mut() {
            r.stop();
        }
    }
}
