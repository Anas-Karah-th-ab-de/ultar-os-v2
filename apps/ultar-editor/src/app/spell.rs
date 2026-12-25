//! The spelling check (F7, `ultar_spelling`): the word the dictionaries do not know is selected
//! and asked about; a suggestion replaces it in one undo step.

use super::*;
use ultar_office::spell::Speller;
use ultar_spelling::{Answer, Place, Step};

impl Editor {
    /// Uses these dictionaries instead of the system's (tests, other places).
    pub fn set_speller(&mut self, speller: Speller) {
        self.tools.spell.set_speller(speller);
    }

    /// F7: once round the document from the caret on.
    pub(super) fn open_spell(&mut self) -> Result<(), UiError> {
        let b = &self.doc.buffer;
        let at = b.selection().map_or(b.cur, |(start, _)| start);
        let text = b.text.as_str();
        let step = self.tools.spell.start(text, Place { text: 0, at });
        self.spell_step(&step)
    }

    /// Selects the word that is asked about, or says how the check ended.
    fn spell_step(&mut self, step: &Step) -> Result<(), UiError> {
        self.ask = None;
        match step {
            Step::Ask(word) => {
                self.doc.buffer.anchor = Some(word.start.at);
                self.doc.buffer.cur = word.end().at;
                self.ask = Some(Ask::Spell);
            }
            Step::Done => self.message = Some(Label::key("spell.done")),
            Step::Missing => self.message = Some(Label::key("spell.missing")),
        }
        self.rebuild()?;
        let rows = self.rows();
        self.view.reveal(self.doc.caret().line, rows);
        self.draw_text()
    }

    /// An answer to the spelling question; `false`: the action is about something else.
    pub(super) fn spell_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let Some(answer) = self.tools.spell.answer(a) else {
            return Ok(false);
        };
        if answer == Answer::Close {
            self.ask = None;
            return self.rebuild().map(|()| true);
        }
        if let (Answer::Take(new), Some(word)) = (&answer, self.tools.spell.asked()) {
            // the selection is the word: typing the suggestion replaces it (one undo step)
            self.doc.buffer.anchor = Some(word.start.at);
            self.doc.buffer.cur = word.end().at;
            self.doc.buffer.insert(new);
            self.doc.reindex();
            self.titled()?;
        }
        let text = self.doc.buffer.text.as_str();
        let step = self.tools.spell.answered(text, &answer);
        self.spell_step(&step).map(|()| true)
    }
}
