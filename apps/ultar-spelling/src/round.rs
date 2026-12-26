//! Once round the texts of a document: from the caret to the end, then from the beginning to
//! where the check began. A word that starts before the caret is judged whole.

use crate::question::{Answer, Nodes};
use std::borrow::Cow;
use std::sync::Arc;
use ultar_office::spell::{words, Speller};

/// Most suggestions shown.
const MOST: usize = 5;
/// Characters of the text shown on each side of the word.
const AROUND: usize = 32;

/// A place in a document: which of its texts, and the byte in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// Index of the text ([`Texts`]).
    pub text: usize,
    /// Byte in it.
    pub at: usize,
}

/// The texts of a document in reading order: paragraphs and table cells, the cells of a sheet.
pub trait Texts {
    /// How many there are.
    fn count(&self) -> usize;
    /// Text `i`; `None` where there is nothing to check (a picture, a formula).
    fn text(&self, i: usize) -> Option<Cow<'_, str>>;
}

/// One text alone is a document too.
impl Texts for str {
    fn count(&self) -> usize {
        1
    }

    fn text(&self, i: usize) -> Option<Cow<'_, str>> {
        (i == 0).then_some(Cow::Borrowed(self))
    }
}

/// A word the dictionaries do not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// Where it starts.
    pub start: Place,
    /// The word as it is written.
    pub word: String,
    /// The text around it, shortened.
    pub around: String,
    /// The byte the word starts at in it.
    pub within: usize,
}

impl Word {
    /// The place behind it.
    pub fn end(&self) -> Place {
        let at = self.start.at + self.word.len();
        Place { at, ..self.start }
    }
}

/// What a step of the check came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// This word is asked about ([`Spelling::ask`]).
    Ask(Word),
    /// Once round: nothing unknown is left.
    Done,
    /// No dictionary could be read.
    Missing,
}

/// The spelling check of a window.
#[derive(Default)]
pub struct Spelling {
    /// The dictionaries, once read (`None` before the first check or when none could be read).
    speller: Option<Arc<Speller>>,
    /// The dictionaries were looked for.
    tried: bool,
    /// Words the person let stand in this document.
    skip: Vec<String>,
    /// Where the check began.
    began: Place,
    /// It went past the end and on from the beginning.
    around: bool,
    /// The word asked about, and what the dictionaries suggest for it.
    pub(crate) asked: Option<Word>,
    pub(crate) suggestions: Vec<String>,
    pub(crate) nodes: Nodes,
}

impl Spelling {
    /// Uses these dictionaries instead of the system's (tests, other places).
    pub fn set_speller(&mut self, speller: Speller) {
        self.speller = Some(Arc::new(speller));
        self.tried = true;
    }

    /// The words the person let stand in this document; none are left behind.
    pub fn take_skipped(&mut self) -> Vec<String> {
        std::mem::take(&mut self.skip)
    }

    /// Another document: `skipped` are the words that may stand in it.
    pub fn set_skipped(&mut self, skipped: Vec<String>) {
        self.skip = skipped;
        self.asked = None;
    }

    /// The word asked about.
    pub fn asked(&self) -> Option<&Word> {
        self.asked.as_ref()
    }

    /// Begins at `from` (the caret). The dictionaries are read at the first check.
    pub fn start(&mut self, texts: &(impl Texts + ?Sized), from: Place) -> Step {
        if !self.tried {
            self.tried = true;
            self.speller = Speller::system().map(Arc::new);
        }
        self.began = word_start(texts, from);
        self.around = false;
        self.go_on(texts, self.began)
    }

    /// The person answered (the app has put a suggestion in already): on to the next word.
    pub fn answered(&mut self, texts: &(impl Texts + ?Sized), answer: &Answer) -> Step {
        let Some(asked) = self.asked.take() else {
            return Step::Done;
        };
        let mut next = asked.end();
        match answer {
            Answer::Take(new) => {
                next.at = asked.start.at + new.len();
                let began = &mut self.began;
                if began.text == asked.start.text && began.at > asked.start.at {
                    // the text before the place the check began at changed its length
                    began.at = (began.at + new.len()).saturating_sub(asked.word.len());
                }
            }
            Answer::Ignore => self.skip.push(asked.word),
            Answer::Skip => {}
            Answer::Close => return Step::Done,
        }
        self.go_on(texts, next)
    }

    fn go_on(&mut self, texts: &(impl Texts + ?Sized), from: Place) -> Step {
        let Some(speller) = self.speller.clone() else {
            return Step::Missing;
        };
        let mut found = self.unknown(&speller, texts, from);
        if found.is_none() && !self.around {
            self.around = true;
            found = self.unknown(&speller, texts, Place::default());
        }
        self.suggestions.clear();
        self.asked = found;
        let Some(asked) = self.asked.clone() else {
            return Step::Done;
        };
        self.suggestions = speller.suggest(&asked.word, MOST);
        Step::Ask(asked)
    }

    /// The next unknown word from `from` on: to the end of the document, or – the second time
    /// round – to where the check began.
    fn unknown(
        &self,
        speller: &Speller,
        texts: &(impl Texts + ?Sized),
        from: Place,
    ) -> Option<Word> {
        let mut at = from.at;
        for i in from.text..texts.count() {
            if self.around && i > self.began.text {
                return None;
            }
            let text = texts.text(i).unwrap_or_default();
            if let Some((start, end)) = speller.next_unknown(&text, at, &self.skip) {
                let (around, within) = around(&text, start, end);
                let word = Word {
                    start: Place { text: i, at: start },
                    word: text[start..end].to_owned(),
                    around,
                    within,
                };
                return (!self.around || word.start < self.began).then_some(word);
            }
            at = 0;
        }
        None
    }
}

/// `place`, or the start of the word it lies in.
fn word_start(texts: &(impl Texts + ?Sized), place: Place) -> Place {
    if place.text >= texts.count() {
        return place;
    }
    let text = texts.text(place.text).unwrap_or_default();
    let mut all = words(&text, 0).take_while(|(start, _)| *start < place.at);
    let within = all.find(|(_, end)| place.at < *end);
    let at = within.map_or(place.at, |(start, _)| start);
    Place { at, ..place }
}

/// The text around the word at bytes `start..end`: its line, shortened on both sides, and where
/// the word starts in it.
fn around(text: &str, start: usize, end: usize) -> (String, usize) {
    let before = text[..start].rsplit('\n').next().unwrap_or_default();
    let after = text[end..].split('\n').next().unwrap_or_default();
    let cut = before.chars().count().saturating_sub(AROUND);
    let mut out: String = before.chars().skip(cut).collect();
    if cut > 0 {
        out.insert(0, '…');
    }
    let blank = out.len() - out.trim_start().len();
    out.replace_range(..blank, "");
    let within = out.len();
    out.push_str(&text[start..end]);
    out.extend(after.chars().take(AROUND));
    if after.chars().count() > AROUND {
        out.push('…');
    }
    (out.trim_end().to_owned(), within)
}
