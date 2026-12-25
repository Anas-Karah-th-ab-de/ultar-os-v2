//! The reader's state and what each click does. The window is built anew from it
//! ([`crate::view`]); on a wide window the list of sections stands beside the open section, on
//! a narrow one (a phone) the list is a page and a section another.

use crate::book::{self, Section};
use crate::port::Ask;
use crate::view;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{NodeId, Ui, UiError};

/// The languages of the handbook, in the order of the choice.
pub const LANGUAGES: [&str; 3] = ["ar", "en", "de"];
/// Longest search text.
pub const MAX_QUERY: usize = 120;
/// Sections kept for "Back".
pub const MAX_HISTORY: usize = 32;

/// What an operable node means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `manual.section`: open section `n` (index into the handbook).
    Section(usize),
    /// `manual.search`: the search field.
    Search,
    /// `manual.ask`: ask the helper about the open section.
    Ask,
    /// `manual.language`: the language of the handbook.
    Language,
    /// `manual.back`: the section read before (on a phone: back to the list).
    Back,
}

/// The reader.
pub struct ManualApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    port: Box<dyn Ask>,
    lang: &'static str,
    sections: Vec<Section>,
    /// The open section (`None` on a phone: the list).
    open: Option<usize>,
    query: String,
    history: Vec<usize>,
    /// The line under the section after "Ask" (message key).
    notice: Option<&'static str>,
    /// Operable nodes of the built tree.
    pub nodes: Vec<(NodeId, Target)>,
}

impl ManualApp {
    /// The reader in the handbook of `lang` (`ar`, `en`, `de`), asking over `port`.
    pub fn new(ui: Ui, port: Box<dyn Ask>, lang: &str) -> Result<ManualApp, UiError> {
        let lang = LANGUAGES.into_iter().find(|l| *l == lang).unwrap_or("en");
        let mut app = ManualApp {
            ui,
            port,
            lang,
            sections: book::sections(lang),
            open: None,
            query: String::new(),
            history: Vec::new(),
            notice: None,
            nodes: Vec::new(),
        };
        app.rebuild()?;
        Ok(app)
    }

    /// The language of the handbook.
    pub fn lang(&self) -> &'static str {
        self.lang
    }

    /// The sections of the handbook.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// The open section (on a wide window the first one when none was chosen).
    pub fn open(&self) -> Option<usize> {
        match self.open {
            None if !view::compact(&self.ui) => Some(0),
            open => open,
        }
    }

    /// The search text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The sections the list shows (all, or those the search finds).
    pub fn shown(&self) -> Vec<usize> {
        book::search(&self.sections, &self.query)
    }

    /// Whether "Back" has a section to go back to.
    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty() || (view::compact(&self.ui) && self.open.is_some())
    }

    /// The line after "Ask".
    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    /// The node of `target` (first one).
    pub fn node(&self, target: Target) -> Option<NodeId> {
        self.nodes
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(n, _)| *n)
    }

    /// Builds the window anew.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let searching = self.node(Target::Search);
        let searching = searching.is_some_and(|field| self.ui.focused() == Some(field));
        let built = view::build(self)?;
        self.nodes = built;
        // the search goes on where it was: also when the keyboard on the screen took its room
        if let Some(field) = self.node(Target::Search).filter(|_| searching) {
            self.ui.focus(field)?;
        }
        Ok(())
    }

    /// Opens section `i`; the one open before goes onto the history.
    pub fn open_section(&mut self, i: usize) -> Result<(), UiError> {
        if i >= self.sections.len() {
            return Ok(());
        }
        if let Some(before) = self.open().filter(|b| *b != i) {
            if self.history.len() == MAX_HISTORY {
                self.history.remove(0);
            }
            self.history.push(before);
        }
        self.open = Some(i);
        self.notice = None;
        self.rebuild()
    }

    /// "Back": the section read before; on a phone from a section without history the list.
    pub fn back(&mut self) -> Result<(), UiError> {
        match self.history.pop() {
            Some(i) => self.open = Some(i),
            None if view::compact(&self.ui) => self.open = None,
            None => return Ok(()),
        }
        self.notice = None;
        self.rebuild()
    }

    /// Chooses the handbook's language; the same section stays open (ids are the same in every
    /// language).
    pub fn set_language(&mut self, i: usize) -> Result<(), UiError> {
        let Some(lang) = LANGUAGES.get(i).copied() else {
            return Ok(());
        };
        let id = self.open.and_then(|o| self.sections.get(o)).map(|s| s.id);
        self.lang = lang;
        self.sections = book::sections(lang);
        self.open = id.and_then(|id| self.sections.iter().position(|s| s.id == id));
        self.rebuild()
    }

    /// "Ask the helper about this".
    pub fn ask(&mut self) -> Result<(), UiError> {
        let Some(section) = self.open().and_then(|o| self.sections.get(o)) else {
            return Ok(());
        };
        let id = section.id;
        self.notice = Some(if self.port.ask(id) {
            "manual.asked"
        } else {
            "manual.ask.failed"
        });
        self.rebuild()
    }

    /// Takes the toolkit's actions.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            let hit = self
                .nodes
                .iter()
                .find(|(n, _)| *n == action.node)
                .map(|(_, t)| *t);
            let Some(target) = hit else {
                continue;
            };
            match (target, action.kind) {
                (Target::Section(i), ActionKind::Activated) => self.open_section(i)?,
                (Target::Back, ActionKind::Activated) => self.back()?,
                (Target::Ask, ActionKind::Activated) => self.ask()?,
                (Target::Language, ActionKind::Selected(i)) => self.set_language(i)?,
                (Target::Search, ActionKind::TextChanged) => {
                    let text = self.ui.text(action.node)?;
                    self.query = text.chars().take(MAX_QUERY).collect();
                    self.rebuild()?;
                }
                (Target::Search, ActionKind::Submitted) => {
                    if let Some(first) = self.shown().first().copied() {
                        self.open_section(first)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
