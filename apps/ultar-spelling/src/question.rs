//! The question about a word: the word with the text around it, one button per suggestion, and
//! close, ignore, skip. Enter skips, Escape closes.

use crate::round::Spelling;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Text};

/// What the person answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// This word instead.
    Take(String),
    /// The word is right, everywhere in this document.
    Ignore,
    /// This one stays as it is.
    Skip,
    /// Enough.
    Close,
}

/// The buttons of the question.
pub(crate) type Nodes = Vec<(NodeId, Answer)>;

impl Spelling {
    /// Builds the question about the word into the window and opens it; `place` says where the
    /// word stands when the text around it does not (a cell of a sheet).
    pub fn ask(&mut self, ui: &mut Ui, place: Option<Label>) -> Result<(), UiError> {
        self.nodes.clear();
        let Some(asked) = self.asked.clone() else {
            return Ok(());
        };
        let root = ui.root();
        let dialog = ui.add(root, Dialog::new(Label::key("spell.title")))?;
        let said = Label::key_with("spell.unknown", &[("word", &asked.word)]);
        let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        ui.add(dialog, Text::new(said).spec(long))?;
        let muted = |label| Text::new(label).color(ColorRole::TextMuted).spec(long);
        if let Some(place) = place {
            ui.add(dialog, muted(place))?;
        }
        if asked.around != asked.word {
            ui.add(dialog, muted(Label::data(&asked.around)))?;
        }
        if self.suggestions.is_empty() {
            ui.add(dialog, muted(Label::key("spell.no_suggestion")))?;
        } else {
            let row = ui.add(dialog, Flex::row().gap(Space::S8).wrap())?;
            for word in self.suggestions.clone() {
                let button = Button::new(Label::data(&word)).variant(ButtonVariant::Plain);
                self.nodes.push((ui.add(row, button)?, Answer::Take(word)));
            }
        }
        let row = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
        let row = ui.add(dialog, row)?;
        let mut button = |key, answer, variant| {
            let id = ui.add(row, Button::new(Label::key(key)).variant(variant))?;
            self.nodes.push((id, answer));
            Ok::<NodeId, UiError>(id)
        };
        let close = button("spell.close", Answer::Close, ButtonVariant::Plain)?;
        button("spell.ignore", Answer::Ignore, ButtonVariant::Plain)?;
        let skip = button("spell.skip", Answer::Skip, ButtonVariant::Primary)?;
        ui.set_default_action(dialog, Some(skip))?;
        ui.set_cancel_action(dialog, Some(close))?;
        ui.open_dialog(dialog)
    }

    /// What `action` answers; `None`: it is not one of the question's buttons.
    pub fn answer(&self, action: &Action) -> Option<Answer> {
        let pressed = matches!(action.kind, ActionKind::Activated);
        let mut nodes = self.nodes.iter().filter(|_| pressed);
        nodes
            .find(|(n, _)| *n == action.node)
            .map(|(_, a)| a.clone())
    }

    /// The button of `answer` in the question as it was built last.
    pub fn node(&self, answer: &Answer) -> Option<NodeId> {
        let found = self.nodes.iter().find(|(_, a)| a == answer);
        found.map(|(n, _)| *n)
    }
}
