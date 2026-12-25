//! The spelling check (F7, `ultar_spelling`): paragraphs and table cells in reading order. The
//! word that is asked about is selected; a suggestion replaces it in one undo step and keeps its
//! look.

use crate::app::App;
use crate::dialogs::Ask;
use crate::state::{Cell, Cursor};
use std::borrow::Cow;
use ultar_office::doc::{Block, Document, Hit};
use ultar_office::spell::Speller;
use ultar_spelling::{Answer, Place, Spelling, Step, Texts, Word};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

/// Where a text of the document is: the block, and in a table the cell.
type Item = (usize, Option<(usize, usize)>);

/// The texts of a document.
struct Body<'a> {
    document: &'a Document,
    items: Vec<Item>,
}

impl<'a> Body<'a> {
    fn of(document: &'a Document) -> Body<'a> {
        let mut items: Vec<Item> = Vec::new();
        for (b, block) in document.blocks.iter().enumerate() {
            match block {
                Block::Para(_) => items.push((b, None)),
                Block::Table(rows) => {
                    let cells = |(r, row): (usize, &Vec<String>)| {
                        (0..row.len()).map(move |c| (b, Some((r, c))))
                    };
                    items.extend(rows.iter().enumerate().flat_map(cells));
                }
                Block::Picture(_) => {}
            }
        }
        Body { document, items }
    }

    /// The place of a caret; at a picture the text after it.
    fn place(&self, at: Cursor) -> Place {
        let item = (at.block, at.cell.map(|c| (c.row, c.col)));
        let text = self.items.partition_point(|i| *i < item);
        let here = self.items.get(text) == Some(&item);
        let bytes = |t: Cow<str>| t.chars().take(at.ch).map(char::len_utf8).sum();
        let at = self.text(text).filter(|_| here).map_or(0, bytes);
        Place { text, at }
    }

    /// The characters of `word` in the document.
    fn hit(&self, word: &Word) -> Option<Hit> {
        let (block, cell) = *self.items.get(word.start.text)?;
        let text = self.text(word.start.text)?;
        let start = text.get(..word.start.at)?.chars().count();
        let len = word.word.chars().count();
        Some(Hit {
            block,
            cell,
            start,
            len,
        })
    }
}

impl Texts for Body<'_> {
    fn count(&self) -> usize {
        self.items.len()
    }

    fn text(&self, i: usize) -> Option<Cow<'_, str>> {
        let (block, cell) = *self.items.get(i)?;
        match (self.document.blocks.get(block)?, cell) {
            (Block::Para(p), None) => Some(Cow::Owned(p.text())),
            (Block::Table(t), Some((r, c))) => Some(Cow::Borrowed(t.get(r)?.get(c)?.as_str())),
            _ => None,
        }
    }
}

impl App {
    /// Uses these dictionaries instead of the system's (tests, other places).
    pub fn set_speller(&mut self, speller: Speller) {
        self.io.spell.set_speller(speller);
    }

    /// The spelling check: the word asked about and the buttons of the question.
    pub fn spelling(&self) -> &Spelling {
        &self.io.spell
    }

    /// F7: once round the document from the caret on.
    pub(crate) fn open_spell(&mut self) -> Result<(), UiError> {
        self.doc.burst_break();
        let from = (self.doc.selection()).map_or(self.doc.cursor, |(start, _)| start);
        let body = Body::of(&self.doc.document);
        let from = body.place(from);
        let step = self.io.spell.start(&body, from);
        self.spell_step(&step)
    }

    /// Selects the word that is asked about, or says how the check ended.
    fn spell_step(&mut self, step: &Step) -> Result<(), UiError> {
        self.ask = None;
        match step {
            Step::Ask(word) => {
                if let Some(hit) = Body::of(&self.doc.document).hit(word) {
                    let cell = hit.cell.map(|(row, col)| Cell { row, col });
                    let at = |ch| Cursor {
                        block: hit.block,
                        cell,
                        ch,
                    };
                    self.doc.set_pos(at(hit.start), false);
                    self.doc.set_pos(at(hit.start + hit.len), true);
                }
                self.ask = Some(Ask::Spell);
            }
            Step::Done => self.message = Some(Label::key("spell.done")),
            Step::Missing => self.message = Some(Label::key("spell.missing")),
        }
        self.rebuild()?;
        self.reveal();
        self.draw()
    }

    /// An action while the spelling question is open.
    pub(crate) fn spell_action(&mut self, a: &Action) -> Result<(), UiError> {
        let Some(answer) = self.io.spell.answer(a) else {
            return Ok(());
        };
        if answer == Answer::Close {
            return self.close_ask();
        }
        if let (Answer::Take(new), Some(word)) = (&answer, self.io.spell.asked()) {
            let hit = Body::of(&self.doc.document).hit(word);
            self.doc.replace_hits(hit.as_slice(), new);
            self.touch_title();
        }
        let body = Body::of(&self.doc.document);
        let step = self.io.spell.answered(&body, &answer);
        self.spell_step(&step)
    }
}
