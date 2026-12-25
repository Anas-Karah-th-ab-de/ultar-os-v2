//! The spelling check (F7): from the caret on, the next word the dictionaries do not know is
//! selected and asked about – take a suggestion, skip it, ignore it in this document, or
//! close. The dictionaries (`ultar_office::spell`, Hunspell by spellbook) are read once, at
//! the first F7; a word in Arabic letters is judged by the Arabic one, a word in Latin letters
//! by German and English together.

use super::*;
use std::sync::Arc;
use ultar_office::spell::Speller;

/// Most suggestions shown.
const MOST: usize = 5;

/// The state of the spelling check.
#[derive(Default)]
pub(super) struct Spelling {
    /// The dictionaries, once read (`None` before the first F7 or when none could be read).
    speller: Option<Arc<Speller>>,
    /// The dictionaries were looked for.
    tried: bool,
    /// The word asked about (byte range).
    word: Option<(usize, usize)>,
    /// What the dictionaries suggest for it.
    suggestions: Vec<String>,
    /// Words the person let stand in this document.
    pub(super) skip: Vec<String>,
}

/// The parts of the spelling question.
#[derive(Default)]
pub(super) struct SpellNodes {
    /// "Spelling" in the tool bar.
    pub(super) open: Option<NodeId>,
    ignore: Option<NodeId>,
    /// One button per suggestion.
    words: Vec<(NodeId, String)>,
}

impl Editor {
    /// Uses these dictionaries instead of the system's (tests, other places).
    pub fn set_speller(&mut self, speller: Speller) {
        self.tools.spell.speller = Some(Arc::new(speller));
        self.tools.spell.tried = true;
    }

    /// F7: the next unknown word from the caret on.
    pub(super) fn open_spell(&mut self) -> Result<(), UiError> {
        if !self.tools.spell.tried {
            self.tools.spell.tried = true;
            self.tools.spell.speller = Speller::system().map(Arc::new);
        }
        if self.tools.spell.speller.is_none() {
            self.message = Some(Label::key("editor.spell.missing"));
            return self.status();
        }
        let b = &self.doc.buffer;
        let from = b.selection().map_or(b.cur, |(start, _)| start);
        self.spell_from(from)
    }

    /// Asks about the next unknown word from byte `from` on, or says that none is left.
    fn spell_from(&mut self, from: usize) -> Result<(), UiError> {
        let Some(speller) = self.tools.spell.speller.clone() else {
            return Ok(());
        };
        let text = &self.doc.buffer.text;
        match speller.next_unknown(text, from, &self.tools.spell.skip) {
            Some((start, end)) => {
                self.tools.spell.suggestions = speller.suggest(&text[start..end], MOST);
                self.tools.spell.word = Some((start, end));
                self.doc.buffer.anchor = Some(start);
                self.doc.buffer.cur = end;
                self.ask = Some(Ask::Spell);
            }
            None => {
                self.tools.spell.word = None;
                self.ask = None;
                self.message = Some(Label::key("editor.spell.done"));
            }
        }
        self.rebuild()?;
        let rows = self.rows();
        self.view.reveal(self.doc.caret().line, rows);
        self.draw_text()
    }

    /// The word, and one button per suggestion.
    pub(super) fn spell_body(&mut self, dialog: NodeId) -> Result<(), UiError> {
        let word = self
            .tools
            .spell
            .word
            .and_then(|(s, e)| self.doc.buffer.text.get(s..e))
            .unwrap_or_default()
            .to_owned();
        let said = Label::key_with("editor.spell.unknown", &[("word", &word)]);
        self.ui.add(dialog, Text::new(said))?;
        if self.tools.spell.suggestions.is_empty() {
            let none =
                Text::new(Label::key("editor.spell.no_suggestion")).color(ColorRole::TextMuted);
            self.ui.add(dialog, none)?;
            return Ok(());
        }
        let row = self.ui.add(dialog, Flex::row().gap(Space::S8).wrap())?;
        for suggestion in self.tools.spell.suggestions.clone() {
            let button = Button::new(Label::data(&suggestion)).variant(ButtonVariant::Plain);
            let id = self.ui.add(row, button)?;
            self.nodes.finder.spell.words.push((id, suggestion));
        }
        Ok(())
    }

    /// "Ignore" beside "Skip" (the confirming button) and "Close".
    pub(super) fn spell_buttons(&mut self, row: NodeId) -> Result<(), UiError> {
        let ignore = Button::new(Label::key("editor.spell.ignore")).variant(ButtonVariant::Plain);
        self.nodes.finder.spell.ignore = Some(self.ui.add(row, ignore)?);
        Ok(())
    }

    /// A suggestion, "Ignore" or "Skip" of the spelling question; `false` for any other button.
    pub(super) fn spell_button(&mut self, node: Option<NodeId>) -> Result<bool, UiError> {
        let Some((start, end)) = self.tools.spell.word else {
            return Ok(false);
        };
        let n = &self.nodes.finder.spell;
        if let Some((_, word)) = n.words.iter().find(|(b, _)| Some(*b) == node) {
            // the selection is the word: typing the suggestion replaces it (one undo step)
            let word = word.clone();
            self.doc.buffer.anchor = Some(start);
            self.doc.buffer.cur = end;
            self.doc.buffer.insert(&word);
            self.doc.reindex();
            self.titled()?;
            return self.spell_from(start + word.len()).map(|()| true);
        }
        if node == n.ignore {
            let word = self.doc.buffer.text[start..end].to_owned();
            self.tools.spell.skip.push(word);
            return self.spell_from(end).map(|()| true);
        }
        if node == self.nodes.ask_save {
            return self.spell_from(end).map(|()| true);
        }
        Ok(false)
    }
}
