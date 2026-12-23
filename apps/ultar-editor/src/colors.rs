//! The colours of the text: which kind of file it is follows from the name's ending
//! (`ultar_office::code::Lang`), what a word is from the line and from whether a comment that
//! began further up is still open. Colours are roles of the design tokens, so they follow the
//! theme and high contrast. Plain text and files above [`MAX_COLOURED`] have none.

use std::cell::RefCell;
use ultar_office::code::{highlight, Lang, LineState, Tk};
use ultar_textview::Source;
use ultar_ui::tokens::ColorRole;

/// Largest text that is coloured: the open comments are looked for again after every change.
pub const MAX_COLOURED: usize = 1024 * 1024;
/// Longest line that is coloured (a file without line ends, such as packed JSON).
const MAX_LINE: usize = 8 * 1024;

/// How a document is coloured.
#[derive(Default)]
pub(crate) struct Colors {
    lang: Option<Lang>,
    /// The state at the start of each line, as far as it was needed.
    starts: RefCell<Vec<LineState>>,
}

/// The role a kind of word is drawn in (`None`: as text).
fn role(kind: Tk) -> Option<ColorRole> {
    match kind {
        Tk::Keyword => Some(ColorRole::AccentText),
        Tk::Str => Some(ColorRole::Success),
        Tk::Comment => Some(ColorRole::TextMuted),
        Tk::Num => Some(ColorRole::Warning),
        Tk::Name => Some(ColorRole::Info),
        Tk::Text | Tk::Punct => None,
    }
}

impl Colors {
    /// The text changed (`len` bytes now) or has another name.
    pub(crate) fn reset(&mut self, name: Option<&str>, len: usize) {
        self.starts.get_mut().clear();
        let lang = name.map_or(Lang::Plain, Lang::from_path);
        self.lang = (lang != Lang::Plain && len <= MAX_COLOURED).then_some(lang);
    }

    /// The coloured pieces of line `i` of `text`, as byte ranges in the line.
    pub(crate) fn of(&self, text: &dyn Source, i: usize) -> Vec<(usize, usize, ColorRole)> {
        let Some(lang) = self.lang else {
            return Vec::new();
        };
        let mut starts = self.starts.borrow_mut();
        if starts.is_empty() {
            starts.push(LineState::Normal);
        }
        while starts.len() <= i {
            let n = starts.len() - 1;
            let next = highlight(text.line(n), lang, starts[n]).1;
            starts.push(next);
        }
        let line = text.line(i);
        if line.len() > MAX_LINE {
            return Vec::new();
        }
        let pieces = highlight(line, lang, starts[i]).0;
        pieces
            .into_iter()
            .filter_map(|(a, b, kind)| Some((a, b, role(kind)?)))
            .collect()
    }
}
