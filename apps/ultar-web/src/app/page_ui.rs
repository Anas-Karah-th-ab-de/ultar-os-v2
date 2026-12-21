//! What a page asks the person (OFFEN-PLAN 2.10b): its `alert`/`confirm`/`prompt` and the
//! question before leaving as a dialog of the browser, the list of a `<select>`, the file for
//! `<input type=file>` through the system's picker (the Files window, `launcher.pick`), and its
//! context menu as the browser's menu. A page never draws over the browser: the texts of the page
//! are shown as data, inside the browser's own dialogs. One question at a time; the others wait
//! (at most [`MAX_WAITING`], a page that asks more gets "Cancel").

use super::{AppError, Browser};
use crate::engine::page_ui::{
    DialogKind, EditCommand, PageAnswer, PageAsk, PageContext, PageOption,
};
use crate::engine::{RequestId, TabId, WebEngine};
use std::collections::VecDeque;
use std::path::PathBuf;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::geom::Point;
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, Label, Menu, MenuItem, Scroll, Text, TextField,
};

/// Most page questions waiting.
pub const MAX_WAITING: usize = 8;
/// Largest file handed to a page (bytes); a larger one is refused with a note.
pub const MAX_UPLOAD: u64 = 256 << 20;
/// Menu ids of the page's context menu start here.
pub(super) const CONTEXT_BASE: u32 = 3000;

/// The way to the system's file picker.
pub trait FileSource {
    /// Starts the choice of a file; `false` when there is no picker.
    fn ask(&mut self) -> bool;
    /// The chosen file once the person chose: `Some(Some((name, bytes)))`, or `Some(None)`
    /// for cancelled (or too large).
    fn take(&mut self) -> Option<Option<(String, Vec<u8>)>>;
}

/// No picker (a browser without the system bus): every file field is cancelled.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoFiles;

impl FileSource for NoFiles {
    fn ask(&mut self) -> bool {
        false
    }
    fn take(&mut self) -> Option<Option<(String, Vec<u8>)>> {
        None
    }
}

/// The question shown now.
#[derive(Debug, Clone)]
pub enum Shown {
    /// A dialog of the page.
    Dialog {
        /// The dialog.
        dialog: NodeId,
        /// OK (Leave).
        ok: NodeId,
        /// Cancel (Stay); `None` for an alert.
        cancel: Option<NodeId>,
        /// The prompt's text field.
        field: Option<NodeId>,
    },
    /// The options of a `<select>`.
    Choose {
        /// The dialog.
        dialog: NodeId,
        /// The option buttons with their index.
        options: Vec<(NodeId, u32)>,
    },
    /// The picker is open.
    Files,
}

/// The page's questions of the window.
pub struct PageQuestions {
    waiting: VecDeque<(TabId, RequestId, PageAsk)>,
    shown: Option<(TabId, RequestId, Shown)>,
    files: Box<dyn FileSource>,
    /// What the open context menu acts on.
    context: Option<PageContext>,
}

impl Default for PageQuestions {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            shown: None,
            files: Box::new(NoFiles),
            context: None,
        }
    }
}

impl std::fmt::Debug for PageQuestions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageQuestions")
            .field("waiting", &self.waiting.len())
            .field("shown", &self.shown)
            .finish()
    }
}

/// The "no" of a question: Cancel, Stay, no option, no file.
fn refusal(ask: &PageAsk) -> PageAnswer {
    match ask {
        PageAsk::Dialog { .. } => PageAnswer::Dialog {
            ok: false,
            text: String::new(),
        },
        PageAsk::Choose { .. } => PageAnswer::Choose(None),
        PageAsk::Files { .. } => PageAnswer::Files(Vec::new()),
    }
}

/// A file name the browser writes: the last part, without path parts or control characters.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last.chars().filter(|c| !c.is_control()).take(120).collect();
    match clean.trim_start_matches('.') {
        "" => "upload".to_owned(),
        s => s.to_owned(),
    }
}

impl<E: WebEngine> Browser<E> {
    /// The system's picker for the file fields of pages.
    pub fn with_files(mut self, files: Box<dyn FileSource>) -> Browser<E> {
        self.state.page.files = files;
        self
    }

    /// The page question shown now (tests).
    pub fn page_question(&self) -> Option<&Shown> {
        self.state.page.shown.as_ref().map(|(_, _, s)| s)
    }

    /// A page asked: it waits for its turn (too many: refused at once).
    pub(super) fn page_ask(
        &mut self,
        tab: TabId,
        request: RequestId,
        ask: PageAsk,
    ) -> Result<(), AppError> {
        if self.state.page.waiting.len() >= MAX_WAITING {
            return Ok(self.engine.answer_page(request, refusal(&ask))?);
        }
        self.state.page.waiting.push_back((tab, request, ask));
        self.next_page_question()
    }

    /// Shows the next waiting question when none is shown.
    fn next_page_question(&mut self) -> Result<(), AppError> {
        if self.state.page.shown.is_some() {
            return Ok(());
        }
        let Some((tab, request, ask)) = self.state.page.waiting.pop_front() else {
            return Ok(());
        };
        // a question of a tab that is gone, or not shown now, is answered "no"
        let shown_tab = self.state.tabs.active().map(|t| t.engine);
        if shown_tab != Some(tab) {
            self.engine.answer_page(request, refusal(&ask))?;
            return self.next_page_question();
        }
        let shown = match &ask {
            PageAsk::Dialog {
                kind,
                message,
                default,
            } => self.page_dialog(*kind, message, default)?,
            PageAsk::Choose { options, .. } => self.page_choose(options)?,
            PageAsk::Files { .. } => {
                if !self.state.page.files.ask() {
                    self.engine.answer_page(request, refusal(&ask))?;
                    return self.next_page_question();
                }
                Shown::Files
            }
        };
        self.state.page.shown = Some((tab, request, shown));
        Ok(())
    }

    /// The options of a `<select>` as buttons in a dialog of the browser; a heading or a
    /// disabled option cannot be chosen.
    fn page_choose(&mut self, options: &[PageOption]) -> Result<Shown, AppError> {
        let dialog = self
            .ui
            .add(self.ui.root(), Dialog::new(Label::key("web.page.choose")))?;
        let scroll = self.ui.add_sized(
            dialog,
            Scroll::new().flex(Flex::column().gap(Space::S4)),
            Sizing::AUTO.with_height(12.0 * Space::S32.points()),
        )?;
        let mut nodes = Vec::new();
        for (i, o) in options.iter().enumerate() {
            let variant = if o.selected {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Quiet
            };
            let b = self
                .ui
                .add(scroll, Button::new(Label::data(&o.label)).variant(variant))?;
            if !o.enabled || o.group {
                self.ui.set_disabled(b, true)?;
            } else {
                nodes.push((b, i as u32));
            }
        }
        self.ui.open_dialog(dialog)?;
        Ok(Shown::Choose {
            dialog,
            options: nodes,
        })
    }

    fn page_dialog(
        &mut self,
        kind: DialogKind,
        message: &str,
        default: &str,
    ) -> Result<Shown, AppError> {
        let title = match kind {
            DialogKind::BeforeUnload => "web.page.leave.title",
            _ => "web.page.dialog.title",
        };
        let host = self
            .state
            .tabs
            .active()
            .and_then(|t| crate::url::host_of(&t.url))
            .unwrap_or_default();
        let dialog = self.ui.add(
            self.ui.root(),
            Dialog::new(Label::key_with(title, &[("host", &host)])),
        )?;
        self.ui.add(dialog, Text::new(Label::data(message)))?;
        let field = match kind {
            DialogKind::Prompt => Some(self.ui.add(
                dialog,
                TextField::new(Label::key("web.page.prompt.field")).text(default),
            )?),
            _ => None,
        };
        let row = self.ui.add(dialog, Flex::row().gap(Space::S8))?;
        let (ok_key, cancel_key) = match kind {
            DialogKind::BeforeUnload => ("web.page.leave", Some("web.page.stay")),
            DialogKind::Alert => ("web.page.ok", None),
            _ => ("web.page.ok", Some("web.page.cancel")),
        };
        let cancel = match cancel_key {
            Some(k) => Some(self.ui.add(row, Button::new(Label::key(k)))?),
            None => None,
        };
        let ok = self.ui.add(
            row,
            Button::new(Label::key(ok_key)).variant(ButtonVariant::Primary),
        )?;
        self.ui.open_dialog(dialog)?;
        Ok(Shown::Dialog {
            dialog,
            ok,
            cancel,
            field,
        })
    }

    /// Answers the shown question and shows the next one.
    fn page_answer(&mut self, answer: PageAnswer) -> Result<(), AppError> {
        let Some((_, request, shown)) = self.state.page.shown.take() else {
            return Ok(());
        };
        if let Shown::Dialog { dialog, .. } | Shown::Choose { dialog, .. } = shown {
            crate::chrome::panels::close(&mut self.ui, dialog);
        }
        self.engine.answer_page(request, answer)?;
        self.next_page_question()
    }

    /// An action on the shown page question; `false` when it was none.
    pub(super) fn page_action(&mut self, action: &Action) -> Result<bool, AppError> {
        let Some((_, _, shown)) = self.state.page.shown.clone() else {
            return Ok(false);
        };
        let node = action.node;
        let answer = match (&shown, action.kind) {
            (
                Shown::Dialog {
                    dialog,
                    ok,
                    cancel,
                    field,
                },
                kind,
            ) => {
                let closed = kind == ActionKind::Closed && node == *dialog;
                let submitted = kind == ActionKind::Submitted && Some(node) == *field;
                if (kind == ActionKind::Activated && node == *ok) || submitted {
                    let text = match field {
                        Some(f) => self.ui.text(*f)?.to_string(),
                        None => String::new(),
                    };
                    PageAnswer::Dialog { ok: true, text }
                } else if closed || (kind == ActionKind::Activated && Some(node) == *cancel) {
                    PageAnswer::Dialog {
                        ok: false,
                        text: String::new(),
                    }
                } else {
                    return Ok(false);
                }
            }
            (Shown::Choose { dialog, options }, kind) => {
                if kind == ActionKind::Closed && node == *dialog {
                    PageAnswer::Choose(None)
                } else if let (ActionKind::Activated, Some((_, i))) =
                    (kind, options.iter().find(|(n, _)| *n == node))
                {
                    PageAnswer::Choose(Some(*i))
                } else {
                    return Ok(false);
                }
            }
            (Shown::Files, _) => return Ok(false),
        };
        self.page_answer(answer)?;
        Ok(true)
    }

    /// Takes the picker's answer: the chosen file is copied into the engine's own folder (the
    /// engine reads it there, never anything else of the person) and its path handed over.
    pub(super) fn take_file(&mut self) -> Result<(), AppError> {
        if !matches!(self.state.page.shown, Some((_, _, Shown::Files))) {
            return Ok(());
        }
        let Some(picked) = self.state.page.files.take() else {
            return Ok(());
        };
        let path = picked.and_then(|(name, bytes)| self.upload(&name, &bytes));
        let paths = path.map(|p| p.to_string_lossy().into_owned());
        self.page_answer(PageAnswer::Files(paths.into_iter().collect()))
    }

    /// Writes the chosen file into `<profile>/engine/uploads/` (replacing what was there).
    fn upload(&self, name: &str, bytes: &[u8]) -> Option<PathBuf> {
        let dir = self.paths.as_ref()?.profile.join("engine").join("uploads");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(safe_name(name));
        std::fs::write(&path, bytes).ok()?;
        Some(path)
    }

    /// The page's context menu: what the browser can do with what is under the pointer.
    pub(super) fn page_context(&mut self, c: PageContext) -> Result<(), AppError> {
        let (Some(page), Some(tab)) = (self.chrome.page, self.state.tabs.active()) else {
            return Ok(());
        };
        if tab.engine != c.tab {
            return Ok(());
        }
        let (can_back, can_forward) = (tab.can_back, tab.can_forward);
        let mut items = Vec::new();
        let id = |n: u32| CONTEXT_BASE + n;
        if c.link.is_some() {
            items.push(MenuItem::new(id(1), Label::key("web.ctx.link_tab")));
        }
        if c.image.is_some() {
            items.push(MenuItem::new(id(2), Label::key("web.ctx.image_tab")));
        }
        if c.editable || c.selection {
            let edits: &[(u32, &str)] = if c.editable {
                &[
                    (10, "web.ctx.cut"),
                    (11, "web.ctx.copy"),
                    (12, "web.ctx.paste"),
                    (13, "web.ctx.select_all"),
                ]
            } else {
                &[(11, "web.ctx.copy")]
            };
            for (n, key) in edits {
                items.push(MenuItem::new(id(*n), Label::key(*key)));
            }
        }
        let mut back = MenuItem::new(id(20), Label::key("web.ctx.back"));
        if !can_back {
            back = back.disabled();
        }
        if !items.is_empty() {
            back = back.separated();
        }
        let mut forward = MenuItem::new(id(21), Label::key("web.ctx.forward"));
        if !can_forward {
            forward = forward.disabled();
        }
        items.extend([
            back,
            forward,
            MenuItem::new(id(22), Label::key("web.ctx.reload")),
        ]);
        let Some(rect) = self.ui.rect(page) else {
            return Ok(());
        };
        let s = self.ui.env().scale.max(0.1);
        let pos = Point::new(rect.x + c.x as f32 / s, rect.y + c.y as f32 / s);
        self.ui.open_context_menu(page, pos, Menu::new(items))?;
        self.state.page.context = Some(c);
        Ok(())
    }

    /// A choice in the page's context menu.
    pub(super) fn context_chosen(&mut self, id: u32) -> Result<(), AppError> {
        let Some(c) = self.state.page.context.take() else {
            return Ok(());
        };
        let tab = c.tab;
        match id - CONTEXT_BASE {
            1 => {
                if let Some(url) = c.link {
                    self.open_from_context(tab, &url)?;
                }
            }
            2 => {
                if let Some(url) = c.image {
                    self.open_from_context(tab, &url)?;
                }
            }
            n @ 10..=13 => {
                let command = EditCommand::ALL[(n - 10) as usize];
                self.engine.edit(tab, command)?;
            }
            20 => self.engine.back(tab)?,
            21 => self.engine.forward(tab)?,
            22 => self.engine.reload(tab)?,
            _ => {}
        }
        Ok(())
    }

    fn open_from_context(&mut self, tab: TabId, url: &str) -> Result<(), AppError> {
        self.engine_event(crate::engine::EngineEvent::NewTab {
            opener: tab,
            url: url.to_owned(),
        })
    }

    /// A `<select>` list or dialog of a tab that closes, or a window that loses the tab, gives
    /// "no"; the next question comes.
    pub(super) fn page_tab_gone(&mut self, tab: TabId) -> Result<(), AppError> {
        let gone: Vec<_> = self
            .state
            .page
            .waiting
            .iter()
            .filter(|(t, _, _)| *t == tab)
            .map(|(_, r, a)| (*r, refusal(a)))
            .collect();
        self.state.page.waiting.retain(|(t, _, _)| *t != tab);
        for (request, answer) in gone {
            self.engine.answer_page(request, answer)?;
        }
        if matches!(&self.state.page.shown, Some((t, _, _)) if *t == tab) {
            let answer = match &self.state.page.shown {
                Some((_, _, Shown::Dialog { .. })) => PageAnswer::Dialog {
                    ok: false,
                    text: String::new(),
                },
                Some((_, _, Shown::Choose { .. })) => PageAnswer::Choose(None),
                _ => PageAnswer::Files(Vec::new()),
            };
            self.page_answer(answer)?;
        }
        Ok(())
    }
}

#[cfg(feature = "bus")]
pub use picked::PickedFiles;

#[cfg(feature = "bus")]
mod picked {
    use super::{FileSource, MAX_UPLOAD};
    use ultar_pick::{Picked, Picker, Purpose};

    /// The system's picker: the Files window, the chosen file handed over open
    /// (`launcher.pick`); the browser reads it (at most [`MAX_UPLOAD`]).
    pub struct PickedFiles(pub Picker);

    impl FileSource for PickedFiles {
        fn ask(&mut self) -> bool {
            if !self.0.available() {
                return false;
            }
            self.0.ask(Purpose::File, String::new());
            true
        }

        fn take(&mut self) -> Option<Option<(String, Vec<u8>)>> {
            Some(match self.0.take()? {
                Picked::Open(kept, name) => {
                    let mut file = kept.file();
                    ultar_pick::read_bounded(&mut file, MAX_UPLOAD)
                        .ok()
                        .flatten()
                        .map(|bytes| (name, bytes))
                }
                _ => None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_names_no_path_and_no_hidden_file() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\x\\Bericht.pdf"), "Bericht.pdf");
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name(""), "upload");
        assert_eq!(safe_name("a\nb.txt"), "ab.txt");
    }
}
