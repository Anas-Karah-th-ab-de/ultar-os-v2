//! What a page asks the person (OFFEN-PLAN 2.10b): its `alert`/`confirm`/`prompt` and the
//! question before leaving as a dialog of the browser, the list of a `<select>`, and the files
//! for `<input type=file>` through the system's picker (the Files window, `launcher.pick`; one
//! file per choice, "Add another file" for a field that takes several). The context menu is in
//! `page_context.rs`. A page never draws over the browser: the texts of the page are shown as
//! data, inside the browser's own dialogs. One question at a time; the others wait (at most
//! [`MAX_WAITING`], a page that asks more gets "Cancel").

use super::{AppError, Browser};
use crate::engine::page_ui::{DialogKind, PageAnswer, PageAsk, PageContext, PageOption, MAX_FILES};
use crate::engine::{RequestId, TabId, WebEngine};
use std::collections::VecDeque;
use std::path::PathBuf;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Scroll, Text, TextField};

/// Most page questions waiting.
pub const MAX_WAITING: usize = 8;
/// Largest file handed to a page (bytes); a larger one is refused with a note.
pub const MAX_UPLOAD: u64 = 256 << 20;
/// What the system's picker handed over.
pub enum FileAnswer {
    /// A file for the page: its name and what it holds (at most [`MAX_UPLOAD`]).
    Opened(String, Vec<u8>),
    /// A new file the person named, to save into (the context menu's "Save image as").
    SaveTo(Box<dyn SaveTarget>),
    /// Nothing: cancelled, too large, refused.
    Nothing,
}

/// A new file chosen in the picker to save into.
pub trait SaveTarget {
    /// Writes `bytes` as the whole file.
    fn save(&mut self, bytes: &[u8]) -> std::io::Result<()>;
}

/// The way to the system's file picker.
pub trait FileSource {
    /// Starts the choice of a file to read; `false` when there is no picker.
    fn ask(&mut self) -> bool;
    /// Starts the choice of a place and a name (suggesting `name`) to save into; `false` when
    /// there is no picker.
    fn ask_save(&mut self, _name: &str) -> bool {
        false
    }
    /// The picker's answer once the person chose; every question gets exactly one, a cancel
    /// too ([`FileAnswer::Nothing`]).
    fn take(&mut self) -> Option<FileAnswer>;
}

/// No picker (a browser without the system bus): every file field is cancelled.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoFiles;

impl FileSource for NoFiles {
    fn ask(&mut self) -> bool {
        false
    }
    fn take(&mut self) -> Option<FileAnswer> {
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
    /// The picker is open for a file field (`multiple`: it takes several).
    Files {
        /// The field takes several files.
        multiple: bool,
    },
    /// A file was added to a field that takes several: another one, or done.
    More {
        /// The dialog.
        dialog: NodeId,
        /// "Add another file".
        add: NodeId,
        /// "Done".
        done: NodeId,
    },
}

/// The page's questions of the window.
pub struct PageQuestions {
    waiting: VecDeque<(TabId, RequestId, PageAsk)>,
    shown: Option<(TabId, RequestId, PageAsk, Shown)>,
    pub(super) files: Box<dyn FileSource>,
    /// The copies of the files chosen so far for the shown file field.
    chosen: Vec<String>,
    /// What the open context menu acts on.
    pub(super) context: Option<PageContext>,
    /// A picture being saved through the picker (`page_context.rs`).
    pub(super) saving: Option<super::page_context::Saving>,
    /// Text for the clipboard (the context menu's "Copy link address").
    pub(super) copy: Option<String>,
    /// Pasting into the page (`paste.rs`).
    pub(super) paste: super::paste::Paste,
}

impl Default for PageQuestions {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            shown: None,
            files: Box::new(NoFiles),
            chosen: Vec::new(),
            context: None,
            saving: None,
            copy: None,
            paste: super::paste::Paste::default(),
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
        self.state.page.shown.as_ref().map(|(.., s)| s)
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
    pub(super) fn next_page_question(&mut self) -> Result<(), AppError> {
        if self.state.page.shown.is_some() {
            return Ok(());
        }
        // the picker asks one thing at a time: a file field waits for a picture being saved
        let saving = self.picking_save();
        let Some((tab, request, ask)) = self.state.page.waiting.pop_front() else {
            return Ok(());
        };
        if saving && matches!(ask, PageAsk::Files { .. }) {
            self.state.page.waiting.push_front((tab, request, ask));
            return Ok(());
        }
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
            PageAsk::Files { multiple, .. } => {
                self.state.page.chosen.clear();
                self.clear_uploads();
                if !self.state.page.files.ask() {
                    self.engine.answer_page(request, refusal(&ask))?;
                    return self.next_page_question();
                }
                Shown::Files {
                    multiple: *multiple,
                }
            }
        };
        self.state.page.shown = Some((tab, request, ask, shown));
        Ok(())
    }

    /// The window was built anew, and the dialog of a question went with it: it is asked again.
    pub(super) fn ask_again(&mut self) -> Result<(), AppError> {
        let front = self.state.tabs.active().map(|t| t.engine);
        match &self.state.page.shown {
            // (the picker is a window of its own)
            None | Some((.., Shown::Files { .. })) => return Ok(()),
            Some((tab, _, _, Shown::More { .. })) if front == Some(*tab) => {
                return self.more_files();
            }
            _ => {}
        }
        if let Some((tab, request, ask, _)) = self.state.page.shown.take() {
            self.state.page.waiting.push_front((tab, request, ask));
        }
        self.next_page_question()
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
        let row = self.ui.add(dialog, Flex::row().gap(Space::S8).wrap())?;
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
        let Some((_, request, _, shown)) = self.state.page.shown.take() else {
            return Ok(());
        };
        if let Shown::Dialog { dialog, .. }
        | Shown::Choose { dialog, .. }
        | Shown::More { dialog, .. } = shown
        {
            crate::chrome::panels::close(&mut self.ui, dialog);
        }
        self.state.page.chosen.clear();
        self.engine.answer_page(request, answer)?;
        self.next_page_question()
    }

    /// An action on the shown page question; `false` when it was none.
    pub(super) fn page_action(&mut self, action: &Action) -> Result<bool, AppError> {
        let Some((_, _, ask, shown)) = self.state.page.shown.clone() else {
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
                    refusal(&ask)
                } else {
                    return Ok(false);
                }
            }
            (Shown::Choose { dialog, options }, kind) => {
                if kind == ActionKind::Closed && node == *dialog {
                    refusal(&ask)
                } else if let (ActionKind::Activated, Some((_, i))) =
                    (kind, options.iter().find(|(n, _)| *n == node))
                {
                    PageAnswer::Choose(Some(*i))
                } else {
                    return Ok(false);
                }
            }
            (Shown::More { dialog, add, done }, kind) => {
                return self.more_action(node, kind, (*dialog, *add, *done));
            }
            (Shown::Files { .. }, _) => return Ok(false),
        };
        self.page_answer(answer)?;
        Ok(true)
    }

    /// Takes the picker's answer: the chosen file is copied into the engine's own folder (the
    /// engine reads it there, never anything else of the person). A field that takes several
    /// asks for another one; otherwise (or after a cancel) the copies go to the page.
    pub(super) fn take_file(&mut self) -> Result<(), AppError> {
        let multiple = match self.state.page.shown {
            Some((.., Shown::Files { multiple })) => multiple,
            _ if self.picking_save() => {
                return match self.state.page.files.take() {
                    Some(answer) => self.save_target(answer),
                    None => Ok(()),
                };
            }
            _ => return Ok(()),
        };
        let Some(answer) = self.state.page.files.take() else {
            return Ok(());
        };
        if let FileAnswer::Opened(name, bytes) = answer {
            if let Some(path) = self.upload(&name, &bytes) {
                self.state
                    .page
                    .chosen
                    .push(path.to_string_lossy().into_owned());
                if multiple && self.state.page.chosen.len() < MAX_FILES {
                    return self.more_files();
                }
            }
        }
        let chosen = std::mem::take(&mut self.state.page.chosen);
        self.page_answer(PageAnswer::Files(chosen))
    }

    /// The question after a file of a field that takes several: another one, or done.
    fn more_files(&mut self) -> Result<(), AppError> {
        let count = self.state.page.chosen.len().to_string();
        let dialog = self.ui.add(
            self.ui.root(),
            Dialog::new(Label::key_with("web.page.files.more", &[("count", &count)])),
        )?;
        let row = self.ui.add(dialog, Flex::row().gap(Space::S8).wrap())?;
        let add = self
            .ui
            .add(row, Button::new(Label::key("web.page.files.add")))?;
        let done = self.ui.add(
            row,
            Button::new(Label::key("web.page.files.done")).variant(ButtonVariant::Primary),
        )?;
        self.ui.open_dialog(dialog)?;
        if let Some((.., shown)) = self.state.page.shown.as_mut() {
            *shown = Shown::More { dialog, add, done };
        }
        Ok(())
    }

    /// "Add another file", "Done", or closed (Cancel: no file at all).
    fn more_action(
        &mut self,
        node: NodeId,
        kind: ActionKind,
        (dialog, add, done): (NodeId, NodeId, NodeId),
    ) -> Result<bool, AppError> {
        let closed = kind == ActionKind::Closed && node == dialog;
        let activated = kind == ActionKind::Activated;
        if activated && node == add {
            crate::chrome::panels::close(&mut self.ui, dialog);
            if self.state.page.files.ask() {
                if let Some((.., shown)) = self.state.page.shown.as_mut() {
                    *shown = Shown::Files { multiple: true };
                }
                return Ok(true);
            }
        } else if closed {
            self.state.page.chosen.clear();
        } else if !(activated && node == done) {
            return Ok(false);
        }
        let chosen = std::mem::take(&mut self.state.page.chosen);
        self.page_answer(PageAnswer::Files(chosen))?;
        Ok(true)
    }

    /// The engine's folder for the files of the page's file fields.
    fn uploads(&self) -> Option<PathBuf> {
        Some(self.paths.as_ref()?.profile.join("engine").join("uploads"))
    }

    /// Empties the folder before a new file field (the copies of the last one go).
    fn clear_uploads(&self) {
        if let Some(dir) = self.uploads() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Writes a chosen file into `<profile>/engine/uploads/` under a name of its own (a second
    /// file of the same name gets a number in front).
    fn upload(&self, name: &str, bytes: &[u8]) -> Option<PathBuf> {
        let dir = self.uploads()?;
        std::fs::create_dir_all(&dir).ok()?;
        let name = safe_name(name);
        let path = (1..=MAX_FILES)
            .map(|n| match n {
                1 => dir.join(&name),
                n => dir.join(format!("{n}-{name}")),
            })
            .find(|p| !p.exists())?;
        std::fs::write(&path, bytes).ok()?;
        Some(path)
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
        let no = match &self.state.page.shown {
            Some((t, _, ask, _)) if *t == tab => refusal(ask),
            _ => return Ok(()),
        };
        self.page_answer(no)
    }
}

#[cfg(feature = "bus")]
pub use picked::PickedFiles;

#[cfg(feature = "bus")]
mod picked {
    use super::{FileAnswer, FileSource, SaveTarget, MAX_UPLOAD};
    use ultar_pick::{Kept, Picked, Picker, Purpose};

    /// The system's picker: the Files window, the chosen file handed over open
    /// (`launcher.pick`); the browser reads it (at most [`MAX_UPLOAD`]) or saves into it.
    pub struct PickedFiles(pub Picker);

    impl SaveTarget for Kept {
        fn save(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            Kept::save(self, bytes)
        }
    }

    impl FileSource for PickedFiles {
        fn ask(&mut self) -> bool {
            if !self.0.available() {
                return false;
            }
            self.0.ask_answered(Purpose::File, String::new());
            true
        }

        fn ask_save(&mut self, name: &str) -> bool {
            if !self.0.available() {
                return false;
            }
            self.0
                .ask_answered(Purpose::Save, ultar_pick::save_start(name));
            true
        }

        fn take(&mut self) -> Option<FileAnswer> {
            Some(match self.0.take()? {
                Picked::Open(kept, name) => {
                    let mut file = kept.file();
                    match ultar_pick::read_bounded(&mut file, MAX_UPLOAD) {
                        Ok(Some(bytes)) => FileAnswer::Opened(name, bytes),
                        _ => FileAnswer::Nothing,
                    }
                }
                Picked::Save(kept, _) => FileAnswer::SaveTo(Box::new(kept)),
                Picked::Failed => FileAnswer::Nothing,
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
