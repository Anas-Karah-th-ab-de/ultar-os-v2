//! The word processor window: a tool bar (three layout classes), the document drawn by
//! [`Artist`] over a [`Layout`] (paper pages or a flowing column), a status line (name, page,
//! words, zoom, message) and the dialogs of [`crate::dialogs`]. The window around the
//! document follows the theme; the paper stays white.

use crate::action::{AgentResult, Out};
use crate::commands::{self, Class, Cmd};
use crate::dialogs::{Ask, Nodes, Then};
use crate::layout::{Geo, Layout, ParaCache};
use crate::paint::Artist;
use crate::place;
use crate::pointer::PointerState;
use crate::recovery::Recovery;
use crate::search::Find;
use crate::state::{Doc, DocError};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_office::doc::Block;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, PixelArea, Text};

/// What the window remembers so that it need not do work twice: the laid out paragraphs, the
/// key of the layout, the formatting at the caret, the word count and the view mode.
pub(crate) struct Memo {
    pub(crate) cache: ParaCache,
    pub(crate) lay_key: Option<(u64, Geo)>,
    pub(crate) fmt_key: u64,
    pub(crate) words: (u64, usize),
    pub(crate) auto_view: bool,
}

impl Default for Memo {
    fn default() -> Memo {
        Memo {
            cache: ParaCache::default(),
            lay_key: None,
            fmt_key: 0,
            words: (u64::MAX, 0),
            auto_view: true,
        }
    }
}

/// What goes out of the window and what waits to be sent: events for the shell, the
/// assistant's answers, the copy for crash recovery and the app's own clipboard.
#[derive(Default)]
pub(crate) struct Io {
    /// The window has a system picker ([`App::set_picker`]).
    pub(crate) picker: bool,
    /// What the picker was asked for and not yet answered: the purpose, and what follows
    /// after saving.
    pub(crate) picking: Option<(crate::dialogs::Purpose, Then)>,
    /// The save into a handed-over file that is under way (`crate::saving`).
    pub(crate) saves: ultar_pick::Saves<Then>,
    /// The PDF that is being written into one.
    pub(crate) exports: ultar_pick::Saves<Then>,
    pub(crate) recovery: Recovery,
    pub(crate) out: Vec<Out>,
    pub(crate) agent_results: Vec<AgentResult>,
    pub(crate) rich: Option<(String, Vec<Block>)>,
    /// The print dialog (`crate::print`).
    pub(crate) print: ultar_printing::Printing,
    /// The spelling check (`crate::spell`).
    pub(crate) spell: ultar_spelling::Spelling,
}

/// The state of the pointer and of vertical caret movement.
#[derive(Default)]
pub(crate) struct Inp {
    pub(crate) goal_x: Option<f32>,
    pub(crate) pointer_state: PointerState,
}

/// The word processor: its tree, its document, its layout and its pictures.
pub struct App {
    pub ui: Ui,
    pub doc: Doc,
    pub(crate) artist: Artist,
    pub lay: Option<Layout>,
    pub scroll: (f32, f32),
    pub areas: PathBuf,
    pub(crate) open_uri: Option<String>,
    pub nodes: Nodes,
    cmds: HashMap<Cmd, NodeId>,
    pub ask: Option<Ask>,
    pub message: Option<Label>,
    pub find: Find,
    pub(crate) memo: Memo,
    pub(crate) io: Io,
    pub(crate) inp: Inp,
}

impl App {
    /// A word processor over `ui` for `doc`; `areas` is where the user's places are bound and
    /// `open_uri` the `files://` address `doc` was opened from.
    pub fn new(ui: Ui, doc: Doc, areas: PathBuf, open_uri: Option<String>) -> Result<App, String> {
        let artist = Artist::new().map_err(|e| format!("fonts: {e:?}"))?;
        let mut app = App {
            ui,
            doc,
            artist,
            lay: None,
            scroll: (0.0, 0.0),
            areas,
            open_uri,
            nodes: Nodes::default(),
            cmds: HashMap::new(),
            ask: None,
            message: None,
            find: Find::default(),
            memo: Memo::default(),
            io: Io::default(),
            inp: Inp::default(),
        };
        app.first_question();
        app.rebuild().map_err(|e| format!("{e:?}"))?;
        let title = app.title();
        app.io.out.push(Out::Title(title));
        Ok(app)
    }

    /// Opens `uri` (a `files://` URI) or starts a new document; the error says why not.
    pub fn open(uri: Option<&str>, areas: &Path) -> (Doc, Option<DocError>) {
        let Some(uri) = uri else {
            return (Doc::new(), None);
        };
        let opened = place::path_of(uri, areas)
            .ok_or(DocError::Missing)
            .and_then(|p| Doc::open(&p));
        match opened {
            Ok(mut doc) => {
                doc.go_to_block(place::block_of(uri).unwrap_or(0));
                (doc, None)
            }
            Err(e) => (Doc::new(), Some(e)),
        }
    }

    /// Keeps copies of unsaved changes in `dir` from now on, and offers the one an earlier
    /// window left behind.
    pub fn set_recovery(&mut self, dir: PathBuf) -> Result<(), UiError> {
        self.io.recovery = Recovery::new(dir);
        if self.doc.dirty() {
            return Ok(());
        }
        self.first_question();
        self.rebuild()
    }

    /// The first question of a new window: a crashed session's copy, else the warning about
    /// parts of the file that cannot be kept.
    fn first_question(&mut self) {
        // a document handed over open has no path: a copy of a new document is not its own
        let handed_over = self.doc.path.is_none() && self.doc.kept.is_some();
        let path = self.doc.path.as_deref();
        let copy = match handed_over {
            true => None,
            false => self.io.recovery.find(path, &self.areas),
        };
        if let Some(copy) = copy {
            self.ask = Some(Ask::Recover { copy });
        } else if !self.doc.lossy.is_empty() && self.doc.kept.is_none() {
            // (a file handed over is never written over then, [`Doc::saves_in_place`])
            self.ask = Some(Ask::Lossy);
        }
    }

    /// Says in the status line why the file did not open.
    pub fn open_failed(&mut self, e: DocError) -> Result<(), UiError> {
        let why = self.ui.translator().t(e.key()).into_owned();
        self.say(Label::key_with("doc.open_failed", &[("reason", &why)]))
    }

    /// Shows `message` in the status line.
    pub fn say(&mut self, message: Label) -> Result<(), UiError> {
        self.message = Some(message);
        self.status()
    }

    /// The window title: the document's name, with a dot while unsaved.
    pub fn title(&self) -> String {
        let (tr, name) = (self.ui.translator(), self.shown_name());
        let dot = if self.doc.dirty() { "\u{2022} " } else { "" };
        format!("{dot}{name} \u{2013} {}", tr.t("app.doc.name"))
    }

    /// The document's name as the window shows it: everything in it is seen.
    pub(crate) fn shown_name(&self) -> String {
        match self.doc.name() {
            Some(name) => plain_name(&name).into_owned(),
            None => self.ui.translator().t("doc.untitled").into_owned(),
        }
    }

    pub(crate) fn touch_title(&mut self) {
        let title = self.title();
        self.io.out.push(Out::Title(title));
    }

    /// What the window has to do (taken once).
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.io.out)
    }

    /// The `files://` address of the open document without a place.
    pub fn open_uri(&self) -> Option<&str> {
        self.open_uri.as_deref()
    }

    /// The tool bar button of a command (none when this layout class does not show it).
    pub fn command_node(&self, cmd: Cmd) -> Option<NodeId> {
        self.cmds.get(&cmd).copied()
    }

    /// The text has the keyboard (the window routes keys to it only then).
    pub fn text_focused(&self) -> bool {
        !self.asking() && self.ui.focused().is_some() && self.ui.focused() == self.nodes.text
    }

    // ---- the tree ----------------------------------------------------------

    /// Builds the whole tree (also after a size change).
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        self.nodes = Nodes::default();
        let class = Class::of(self.ui.size().w);
        if self.memo.auto_view && self.ui.size().w > 8.0 {
            self.memo.auto_view = false;
            self.doc.page_view = class != Class::Compact;
        }
        self.cmds.clear();
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = self.ui.root();
        let bar = self.ui.add(
            root,
            Flex::row()
                .gap(Space::S4)
                .padding(Padding::all(Space::S8))
                .cross(CrossAlign::Center)
                .wrap(),
        )?;
        for cmd in self.offered(commands::shown(class)) {
            let on = self.doc.is_on(cmd);
            let mut b = Button::new(Label::key(commands::key(cmd))).toggled(on);
            if cmd == Cmd::Save {
                b = b.variant(ButtonVariant::Primary);
            } else {
                b = b.variant(ButtonVariant::Plain);
            }
            let id = self.ui.add(bar, b)?;
            self.cmds.insert(cmd, id);
        }
        let text = self.ui.add_sized(
            root,
            PixelArea::new(Label::key("doc.text")),
            Sizing::grow(1),
        )?;
        self.nodes.text = Some(text);
        let row = self.ui.add(
            root,
            Flex::row()
                .padding(Padding::all(Space::S4))
                .main(MainAlign::Start),
        )?;
        self.nodes.status = Some(
            self.ui
                .add(row, Text::new(Label::data("")).color(ColorRole::TextMuted))?,
        );
        self.build_dialog()?;
        if self.ask.is_none() {
            let _ = self.ui.focus(text);
        }
        self.io.print.rebuilt(&mut self.ui)?;
        self.memo.fmt_key = self.doc.format_key();
        self.buttons()?;
        self.memo.lay_key = None;
        self.status()?;
        self.draw()
    }

    /// The commands of `list` this window can do ("Print" needs the print service).
    pub(crate) fn offered(&self, mut list: Vec<Cmd>) -> Vec<Cmd> {
        list.retain(|c| *c != Cmd::Print || self.io.print.offered());
        list
    }

    fn buttons(&mut self) -> Result<(), UiError> {
        for (cmd, off) in [
            (Cmd::Undo, !self.doc.can_undo()),
            (Cmd::Redo, !self.doc.can_redo()),
        ] {
            if let Some(&n) = self.cmds.get(&cmd) {
                self.ui.set_disabled(n, off)?;
            }
        }
        Ok(())
    }

    pub(crate) fn status(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.status else {
            return Ok(());
        };
        if self.memo.words.0 != self.doc.revision() {
            self.memo.words = (self.doc.revision(), self.doc.document.word_count());
        }
        let page = self
            .lay
            .as_ref()
            .and_then(|l| l.caret(&self.doc.cursor))
            .map_or(1, |c| c.page + 1);
        let pages = self.lay.as_ref().map_or(1, |l| l.pages.len());
        let (tr, name) = (self.ui.translator(), self.shown_name());
        let zoom = (self.doc.zoom * 100.0).round() as u32;
        let words = i64::try_from(self.memo.words.1).unwrap_or(i64::MAX);
        let words = Label::key_count("doc.status.words", "count", words);
        let words = words.resolve(tr);
        let (z, p, n) = (zoom.to_string(), page.to_string(), pages.to_string());
        let mut text = Label::key_with(
            "doc.status",
            &[
                ("name", &name),
                ("page", &p),
                ("pages", &n),
                ("words", &words),
                ("zoom", &z),
            ],
        )
        .resolve(tr)
        .into_owned();
        if self.doc.dirty() {
            text.push(' ');
            text.push_str(&tr.t("doc.dirty"));
        }
        if let Some(m) = self.saving_said().as_ref().or(self.message.as_ref()) {
            text.push_str("  \u{b7}  ");
            text.push_str(&m.resolve(tr));
        }
        self.ui.set_label(node, Label::data(&text))
    }

    // ---- after changes -----------------------------------------------------

    /// The document changed: title, tool bar state, caret in view, redraw.
    pub(crate) fn changed(&mut self) -> Result<(), UiError> {
        self.message = None;
        self.touch_title();
        if self.ask == Some(Ask::Find) || !self.find.hits.is_empty() {
            self.find.run(&self.doc);
        }
        self.moved()
    }

    /// The caret was moved from outside (a hand-off to a place): scroll to it and redraw.
    pub fn show_caret(&mut self) -> Result<(), UiError> {
        self.moved()
    }

    /// The caret moved (or the document changed).
    pub(crate) fn moved(&mut self) -> Result<(), UiError> {
        self.ensure_layout();
        self.reveal();
        if self.ask.is_none() && self.memo.fmt_key != self.doc.format_key() {
            return self.rebuild();
        }
        self.buttons()?;
        self.status()?;
        self.draw()
    }

    pub(crate) fn zoom(&mut self, factor: f32) {
        self.doc.zoom =
            (self.doc.zoom * factor).clamp(crate::state::ZOOM_MIN, crate::state::ZOOM_MAX);
        self.memo.lay_key = None;
    }

    // ---- files -------------------------------------------------------------

    /// Puts `doc` in the window (a new document, or one the assistant opened).
    pub(crate) fn install(&mut self, doc: Doc, uri: Option<String>) -> Result<(), UiError> {
        self.io.recovery.clear();
        self.io.saves.forget();
        self.doc = doc;
        self.open_uri = uri;
        self.scroll = (0.0, 0.0);
        self.message = None;
        self.find = Find::default();
        self.io.spell.set_skipped(Vec::new());
        self.memo.auto_view = true;
        self.first_question();
        self.touch_title();
        self.rebuild()
    }

    pub(crate) fn new_doc(&mut self) -> Result<(), UiError> {
        if self.io.saves.covers(self.doc.revision(), Then::New) {
            return Ok(());
        }
        if self.doc.dirty() {
            return self.ask_for(Ask::Unsaved { then: Then::New });
        }
        self.reset_doc()
    }

    pub(crate) fn reset_doc(&mut self) -> Result<(), UiError> {
        self.install(Doc::new(), None)
    }

    pub(crate) fn reason(&self, key: &'static str, name: &str, e: DocError) -> Label {
        let (name, why) = (plain_name(name), self.ui.translator().t(e.key()));
        Label::key_with(key, &[("name", &name), ("reason", &why)])
    }

    /// The window was asked to close.
    pub fn close_requested(&mut self) -> Result<(), UiError> {
        if self.leave_print()? {
            return Ok(());
        }
        if !self.doc.dirty() {
            // a copy that was offered and not answered waits for the next start
            match self.ask {
                Some(Ask::Recover { .. }) => self.io.recovery.leave(),
                _ => self.io.recovery.clear(),
            }
            self.close_window();
            return Ok(());
        }
        if self.ask.is_none() && self.io.saves.covers(self.doc.revision(), Then::Close) {
            return Ok(());
        }
        if !matches!(self.ask, Some(Ask::Unsaved { .. })) {
            self.ask_for(Ask::Unsaved { then: Then::Close })?;
        }
        Ok(())
    }

    /// Time passes (`now` from any steady clock): writes the crash-recovery copy of a
    /// changed document every [`crate::recovery::INTERVAL`].
    pub fn tick(&mut self, now: Duration) {
        self.io.recovery.tick(&self.doc, now);
    }

    // ---- the widgets -------------------------------------------------------

    /// The actions of the widget tree.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            // (it lies above a question that came up meanwhile)
            if self.print_action(&a)? {
                continue;
            }
            if self.ask.is_some() {
                self.dialog_action(&a)?;
                continue;
            }
            if !matches!(a.kind, ActionKind::Activated | ActionKind::Submitted) {
                continue;
            }
            if let Some((&cmd, _)) = self.cmds.iter().find(|(_, &id)| id == a.node) {
                self.do_cmd(cmd)?;
            }
        }
        Ok(())
    }
}
