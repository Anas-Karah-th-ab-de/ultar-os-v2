//! What the PDF library (`ultar_office`) is asked for, and the side that asks it. All of it reads
//! a document from elsewhere, so all of it runs in the helper process ([`crate::apart`]): a
//! question comes in ([`Ask`]), an answer goes out, both in `postcard`'s form, pictures as their
//! size and their bytes.

use crate::library::passages;
use crate::text::PageText;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::sync::Arc;
use ultar_apart::{Kept, Lost};
use ultar_office::hidden::HiddenLine;
use ultar_office::pdf::{OpenError, OutlineItem, PageImage, PdfDoc, PdfInfo};
use ultar_office::pdfedit::sign::{self, Signing};
use ultar_office::pdfedit::{self, redact, Blackout, Change, EditError, FieldId, Mark, PageMarks};

/// The bytes of a document, in memory other processes can read too.
pub type Bytes = Arc<Kept>;

/// One question.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum Ask {
    /// Opens the document, `long` bytes of the memory shared: `Result<Head, OpenError>`.
    Open { long: u64, password: String },
    /// Its bookmarks: `Vec<OutlineItem>`.
    Outline,
    /// Its form fields, notes and other annotations: `PageMarks`.
    Marks,
    /// A picture of a page of at most `most` pixels.
    Draw { page: usize, scale: f32, most: f32 },
    /// The part `area` of the page at `scale`.
    Part {
        page: usize,
        scale: f32,
        area: (u32, u32, u32, u32),
    },
    /// The page as a printer or the text recognition takes it.
    Print { page: usize, dpi: u32, color: bool },
    /// The words of a page with their places: [`PageText`].
    Words { page: usize },
    /// The text of a page in lines: `String`.
    Text { page: usize },
    /// New bytes out of the document, `long` bytes of the memory shared, written into the other
    /// piece of it: `Result<Written, EditError>`.
    Change { long: u64, work: Work },
    /// The passages of a document of another kind (docx, xlsx, a text): `Vec<Passage>`.
    Passages { long: u64, kind: String },
}

impl Ask {
    /// The page it is about, and whether that is drawn.
    pub fn page(&self) -> Option<(usize, bool)> {
        match *self {
            Ask::Draw { page, .. } | Ask::Part { page, .. } | Ask::Print { page, .. } => {
                Some((page, true))
            }
            Ask::Words { page } | Ask::Text { page } => Some((page, false)),
            _ => None,
        }
    }

    /// As it goes to the library.
    pub fn sent(&self) -> Result<Vec<u8>, Lost> {
        postcard::to_allocvec(self).map_err(|_| Lost::Broken)
    }
}

/// What a document says about itself when it was opened.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Head {
    pub info: PdfInfo,
    pub sizes: Vec<(f32, f32)>,
}

/// How many new bytes were written, and where the empty room for a signature is in them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Written {
    pub long: u64,
    pub hole: Option<(usize, usize)>,
}

/// A change of the document; `stamp`: the date written into new annotations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Work {
    Update {
        changes: Vec<Change>,
        stamp: String,
    },
    /// The text in the boxes is highlighted, or its highlight taken away.
    Highlight {
        page: usize,
        boxes: Vec<[f32; 4]>,
        stamp: String,
    },
    /// What lies under the boxes leaves the document.
    Black(Vec<Blackout>),
    /// Hidden text over pages that are pictures.
    Lay(Vec<(usize, Vec<HiddenLine>)>),
    /// Room for a signature on a page, or in a field with a look for it.
    Sign {
        page: usize,
        stamp: String,
    },
    SignField {
        field: FieldId,
        look: Vec<u8>,
        stamp: String,
    },
}

/// New bytes, and the empty room for a signature in them.
type New = (Vec<u8>, Option<(usize, usize)>);

impl Work {
    /// The new bytes begin with the old ones.
    pub fn appends(&self) -> bool {
        !matches!(self, Work::Black(_))
    }

    fn run(&self, old: &Bytes) -> Result<New, EditError> {
        let plain = |new: Vec<u8>| (new, None);
        let signed = |new: sign::Prepared| {
            let (bytes, hole) = new.parts();
            (bytes, Some(hole))
        };
        let who = |stamp| Signing { name: "", stamp };
        match self {
            Work::Update { changes, stamp } => pdfedit::update(old, changes, stamp).map(plain),
            Work::Highlight { page, boxes, stamp } => {
                let change = highlight(old, *page, boxes)?;
                pdfedit::update(old, &[change], stamp).map(plain)
            }
            Work::Black(pages) => redact::redact(old, pages).map(plain),
            Work::Lay(pages) => pdfedit::lay_text(old, pages).map(plain),
            Work::Sign { page, stamp } => sign::prepare(old, *page, &who(stamp)).map(signed),
            Work::SignField { field, look, stamp } => {
                sign::prepare_field(old, *field, &who(stamp), look).map(signed)
            }
        }
    }
}

/// A highlight over `boxes`, or – when they lie in one already – that one taken away. (Decided on
/// the bytes that are changed: what the window knows may be from before the last change.)
fn highlight(old: &Bytes, page: usize, boxes: &[[f32; 4]]) -> Result<Change, EditError> {
    let doc = PdfDoc::open_whole(Arc::clone(old), "").map_err(|_| EditError::Unreadable)?;
    let mid = |b: &[f32; 4]| ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let holds = |r: &[f32; 4]| {
        let mut mids = boxes.iter().map(mid);
        mids.all(|(x, y)| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])
    };
    let marks = doc.marks().highlights;
    let mut over = marks.iter().rev().filter(|h| h.page == page);
    let over = over.find(|h| h.id.is_some() && !boxes.is_empty() && holds(&h.rect));
    Ok(match over.and_then(|h| h.id) {
        Some(id) => Change::Remove { page, id },
        None => Change::Mark {
            page,
            mark: Mark::Highlight(boxes.to_vec()),
        },
    })
}

/// The memory shared with whoever asks.
pub(crate) trait Memory {
    /// The first `long` bytes of the document.
    fn whole(&self, long: u64) -> Option<Bytes>;
    /// Where new bytes are written.
    fn out(&mut self) -> &mut dyn Write;
}

fn said<T: Serialize>(answer: &T) -> Vec<u8> {
    // (nothing is an answer nobody can read: the question failed)
    postcard::to_allocvec(answer).unwrap_or_default()
}

/// A picture as an answer: its width, its height, its bytes; nothing when there is none.
fn picture(picture: Option<(u32, u32, Vec<u8>)>) -> Vec<u8> {
    let Some((w, h, pixels)) = picture else {
        return Vec::new();
    };
    [&w.to_le_bytes()[..], &h.to_le_bytes(), &pixels].concat()
}

/// The size and the pixels in an answer that is a picture with `depth` bytes for each.
pub(crate) fn pixels(answer: Vec<u8>, depth: usize) -> Option<(u32, u32, Vec<u8>)> {
    let number = |at: usize| Some(u32::from_le_bytes(answer.get(at..at + 4)?.try_into().ok()?));
    let (w, h) = (number(0)?, number(4)?);
    let long = (w as usize).checked_mul(h as usize)?.checked_mul(depth)?;
    let mut answer = answer;
    let rest = answer.split_off(8);
    (long > 0 && rest.len() == long).then_some((w, h, rest))
}

/// The side that has the PDF library.
#[derive(Default)]
pub(crate) struct Server {
    doc: Option<PdfDoc>,
}

impl Server {
    /// The answer to `question`; nothing for one that makes no sense.
    pub fn reply(&mut self, memory: &mut dyn Memory, question: &[u8]) -> Vec<u8> {
        let ask = match postcard::from_bytes(question) {
            Ok(ask) => ask,
            Err(_) => return Vec::new(),
        };
        match ask {
            Ask::Open { long, password } => said(&self.open(memory.whole(long), &password)),
            Ask::Change { long, work } => said(&change(memory, long, &work)),
            Ask::Passages { long, kind } => {
                let bytes = memory.whole(long);
                bytes.map_or_else(Vec::new, |bytes| said(&passages(&bytes, &kind)))
            }
            other => {
                let doc = self.doc.as_ref();
                doc.map_or_else(Vec::new, |doc| of(doc, other))
            }
        }
    }

    fn open(&mut self, bytes: Option<Bytes>, password: &str) -> Result<Head, OpenError> {
        let doc = PdfDoc::open_whole(bytes.ok_or(OpenError::Damaged)?, password)?;
        let sizes = (0..doc.pages()).map(|i| doc.page_size(i)).collect();
        let info = doc.info();
        self.doc = Some(doc);
        Ok(Head { info, sizes })
    }
}

/// What is asked of the open document.
fn of(doc: &PdfDoc, ask: Ask) -> Vec<u8> {
    let shown = |p: PageImage| (p.w, p.h, p.rgba);
    match ask {
        Ask::Outline => said::<Vec<OutlineItem>>(&doc.outline()),
        Ask::Marks => said::<PageMarks>(&doc.marks()),
        Ask::Draw { page, scale, most } => {
            picture(doc.render_limited(page, scale, most).map(shown))
        }
        Ask::Part { page, scale, area } => picture(doc.render_part(page, scale, area).map(shown)),
        Ask::Print { page, dpi, color } => picture(doc.render_print(page, dpi, color)),
        Ask::Words { page } => said(&PageText::new(&doc.page_lines(page))),
        Ask::Text { page } => said(&doc.page_text(page)),
        Ask::Open { .. } | Ask::Change { .. } | Ask::Passages { .. } => Vec::new(),
    }
}

/// Writes the new bytes; what was written.
fn change(memory: &mut dyn Memory, long: u64, work: &Work) -> Result<Written, EditError> {
    let old = memory.whole(long).ok_or(EditError::Unreadable)?;
    let (new, hole) = work.run(&old)?;
    let written = memory.out().write_all(&new);
    written.map_err(|_| EditError::Unreadable)?;
    Ok(Written {
        long: new.len() as u64,
        hole,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_over_and_nonsense_is_none() {
        let sent = |w, h, bytes: &[u8]| picture(Some((w, h, bytes.to_vec())));
        assert_eq!(pixels(sent(2, 1, &[7; 6]), 3), Some((2, 1, vec![7; 6])));
        assert_eq!(pixels(picture(None), 3), None);
        for (bad, depth) in [
            (sent(2, 1, &[7; 6]), 4),
            (sent(0, 0, &[]), 4),
            (sent(u32::MAX, u32::MAX, &[7; 6]), 4),
            (vec![1, 0, 0, 0, 1], 1),
        ] {
            assert_eq!(pixels(bad, depth), None);
        }
    }

    #[test]
    fn numbers_a_hostile_page_may_have_come_over_too() {
        let odd = [f32::NAN, f32::INFINITY, -0.0, 1e-40];
        let back: [f32; 4] = postcard::from_bytes(&said(&odd)).unwrap();
        assert_eq!(back.map(f32::to_bits), odd.map(f32::to_bits));
    }
}
