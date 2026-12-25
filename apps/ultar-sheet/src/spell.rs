//! The spelling check (F7, `ultar_spelling`): the cells with text, sheet by sheet, row by row;
//! formulas are left out, numbers are not words. The cell with the word is selected; a suggestion
//! replaces the word in it, in one undo step.

use crate::app::{SheetApp, State};
use crate::ask::Ask;
use std::borrow::Cow;
use ultar_office::sheet::Workbook;
use ultar_office::spell::Speller;
use ultar_spelling::{Answer, Place, Spelling, Step, Texts, Word};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

/// Sheet, row and column of a cell.
type Cell = (usize, u32, u32);

/// The cells with text of a workbook.
struct Cells<'a> {
    wb: &'a Workbook,
    at: Vec<Cell>,
}

impl<'a> Cells<'a> {
    fn of(wb: &'a Workbook) -> Cells<'a> {
        let text = |raw: &str| !raw.starts_with('=') && raw.chars().any(char::is_alphabetic);
        let mut at = Vec::new();
        for (i, sheet) in wb.sheets.iter().enumerate() {
            let cells = sheet.cells.iter().filter(|(_, raw)| text(raw));
            at.extend(cells.map(|(&(r, c), _)| (i, r, c)));
        }
        Cells { wb, at }
    }

    /// The place of the first cell with text from `cell` on.
    fn place(&self, cell: Cell) -> Place {
        let text = self.at.partition_point(|c| *c < cell);
        Place { text, at: 0 }
    }
}

impl Texts for Cells<'_> {
    fn count(&self) -> usize {
        self.at.len()
    }

    fn text(&self, i: usize) -> Option<Cow<'_, str>> {
        let (sheet, r, c) = *self.at.get(i)?;
        Some(Cow::Borrowed(self.wb.sheets.get(sheet)?.get(r, c)))
    }
}

impl SheetApp {
    /// Uses these dictionaries instead of the system's (tests, other places).
    pub fn set_speller(&mut self, speller: Speller) {
        self.waiting.spell.set_speller(speller);
    }

    /// The spelling check: the word asked about and the buttons of the question.
    pub fn spelling(&self) -> &Spelling {
        &self.waiting.spell
    }

    /// F7: once round the workbook from the active cell on.
    pub(crate) fn open_spell(&mut self) -> Result<(), UiError> {
        if self.state != State::Ready {
            return Ok(());
        }
        let (r, c) = self.core.sel.active;
        let cells = Cells::of(&self.core.book.wb);
        let from = cells.place((self.core.book.active, r, c));
        let step = self.waiting.spell.start(&cells, from);
        self.spell_step(&step)
    }

    /// Goes to the cell with the word that is asked about, or says how the check ended.
    fn spell_step(&mut self, step: &Step) -> Result<(), UiError> {
        self.ask = None;
        match step {
            Step::Ask(word) => {
                self.go_to_word(word);
                self.ask = Some(Ask::Spell);
            }
            Step::Done => self.core.say("spell.done"),
            Step::Missing => self.core.say("spell.missing"),
        }
        self.rebuild()
    }

    fn go_to_word(&mut self, word: &Word) {
        let cells = Cells::of(&self.core.book.wb);
        if let Some(&(sheet, r, c)) = cells.at.get(word.start.text) {
            self.core.show_sheet(sheet);
            self.core.sel.select(r, c);
            self.core.reveal();
        }
    }

    /// The question about the word, with the name of its cell.
    pub(crate) fn ask_spell(&mut self) -> Result<(), UiError> {
        let sheet = self.core.book.sheet().name.clone();
        let cell = self.core.cell_name();
        let place = Label::key_with("sheet.spell.cell", &[("sheet", &sheet), ("cell", &cell)]);
        self.waiting.spell.ask(&mut self.ui, Some(place))
    }

    /// An answer to the spelling question; `false`: the action is about something else.
    pub(crate) fn spell_action(&mut self, a: &Action) -> Result<bool, UiError> {
        if self.ask != Some(Ask::Spell) {
            return Ok(false);
        }
        let Some(answer) = self.waiting.spell.answer(a) else {
            return Ok(true);
        };
        if answer == Answer::Close {
            self.ask = None;
            self.rebuild()?;
            self.focus_grid();
            return Ok(true);
        }
        if let (Answer::Take(new), Some(word)) = (&answer, self.waiting.spell.asked()) {
            let (r, c) = self.core.sel.active;
            let mut raw = self.core.book.sheet().get(r, c).to_owned();
            if raw.get(word.start.at..word.end().at) == Some(&word.word) {
                raw.replace_range(word.start.at..word.end().at, new);
                self.core.book.set(r, c, &raw);
            }
        }
        let cells = Cells::of(&self.core.book.wb);
        let step = self.waiting.spell.answered(&cells, &answer);
        self.spell_step(&step).map(|()| true)
    }
}
