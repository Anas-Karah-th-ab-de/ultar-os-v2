//! Changes to a PDF written as an incremental update (PDF 32000-1:2008 §7.5.6): the file's
//! bytes stay as they are and one section is appended – the changed and new objects, a
//! cross-reference section of the same kind as the file's last one (a table or a stream) and
//! a trailer that points back at it. Every earlier revision stays inside the file, so taking
//! back the last change is cutting the file at its old length, and a viewer that ignores the
//! update still shows the document as it was.
//!
//! What can change: new annotations – a highlight over text, a note, ink (a handwritten
//! signature) – each with its own appearance stream, so every viewer draws them as this one
//! does, the values of form fields (text, check boxes, radio buttons, single choices), an
//! annotation put elsewhere on its page or into another size ([`place`]), and a note, a
//! drawing or a highlight taken off its page (the file keeps it in its earlier revision, as
//! every incremental update does). A page that is a picture gets hidden text to be searched
//! ([`lay_text`]). A digital signature (PAdES) is its own last update ([`sign`]). Encrypted
//! files are refused: their strings and streams would have to be encrypted as well. Only parts
//! blacked out for good ([`redact`](redact::redact)) give a new file: nothing may stay behind.
//!
//! Points come in the coordinates the reader uses for a page (PDF points, origin at the
//! lower left of the shown page, y up – [`crate::pdf::Word`]); they are taken back into the
//! page's user space here (crop box offset and `/Rotate` undone).

mod annot;
mod form;
mod layer;
pub mod place;
#[cfg(test)]
mod place_tests;
pub(crate) mod raw;
pub mod redact;
mod sigfield;
#[cfg(test)]
mod sigfield_tests;
pub mod sign;
#[cfg(test)]
pub(crate) mod tests;

pub use form::{marks, FieldKind, FieldOption, FormField, NoteMark, PageMarks};
pub use layer::lay_text;
pub use place::{Piece, PieceKind};
pub use redact::{redact, Blackout};
pub use sigfield::SignatureField;

use crate::pdf::Whole;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::{Array, Dict, ObjRef, ObjectIdentifier};
use hayro::hayro_syntax::reader::{Reader, ReaderExt};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Point};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

/// Most objects of a file (ISO 32000, Annex C). In one whose trailer counts further, changes would
/// come under numbers that are taken, or need a table without end.
const MOST_OBJECTS: u32 = 8_388_607;

/// Why a change could not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EditError {
    /// The file is encrypted.
    Encrypted,
    /// Its end (cross-reference, trailer) or an object it names cannot be read.
    Unreadable,
    /// The page or the field does not exist.
    Missing,
    /// The signature field asks for a signature of another kind.
    Unfit,
}

/// A form field, by the object number of its widget annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FieldId {
    pub num: u32,
    pub gen: i32,
}

/// A new annotation.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mark {
    /// Highlighted text: one box per run of words (x0, y0, x1, y1).
    Highlight(Vec<[f32; 4]>),
    /// A note: its icon's upper left corner and the text it holds.
    Note { at: (f32, f32), text: String },
    /// Ink: the strokes drawn (a handwritten signature) and the pen's width in points.
    Ink {
        strokes: Vec<Vec<(f32, f32)>>,
        width: f32,
    },
}

/// One change.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Change {
    /// A new annotation on page `page` (from 0).
    Mark { page: usize, mark: Mark },
    /// A text or choice field's new value and its look: content stream operators that draw it
    /// in the field's box (origin at its lower left, in points; see [`FormField::size`]).
    Text {
        field: FieldId,
        value: String,
        look: Vec<u8>,
    },
    /// A check box ticked or cleared.
    Check { field: FieldId, on: bool },
    /// A radio button chosen; the others of its group are cleared.
    Radio { field: FieldId },
    /// Annotation `id` taken off page `page`, with the pop-up window that belongs to it.
    Remove { page: usize, id: FieldId },
    /// Annotation `id` of page `page` put into the box `to` (x0, y0, x1, y1).
    Place {
        page: usize,
        id: FieldId,
        to: [f32; 4],
    },
}

/// Most points a stroke of ink keeps, most strokes in one annotation.
pub const MAX_INK_POINTS: usize = 4096;
pub const MAX_STROKES: usize = 64;

/// An update of `bytes` at its start: what the end of the file says, the document, and the
/// section to be appended.
fn begin<B: Whole>(bytes: &Arc<B>) -> Result<(Tail, Pdf, Section), EditError> {
    let tail = Tail::read((**bytes).as_ref())?;
    let pdf = Pdf::new(Arc::clone(bytes)).map_err(|_| EditError::Unreadable)?;
    let bytes = (**bytes).as_ref();
    let sep = !matches!(bytes.last(), Some(b'\n' | b'\r'));
    let sec = Section {
        base: bytes.len() + usize::from(sep),
        out: if sep { b"\n".to_vec() } else { Vec::new() },
        next: tail.size,
        written: BTreeMap::new(),
    };
    Ok((tail, pdf, sec))
}

/// The document `bytes` with `changes` appended as one incremental update. `stamp` is the
/// modification date written into new annotations (`D:YYYYMMDDHHmmSSZ`).
pub fn update<B: Whole>(
    bytes: &Arc<B>,
    changes: &[Change],
    stamp: &str,
) -> Result<Vec<u8>, EditError> {
    let (tail, pdf, mut sec) = begin(bytes)?;
    let mut new_annots: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    let mut gone: BTreeMap<usize, Vec<FieldId>> = BTreeMap::new();
    for change in changes {
        match change {
            Change::Mark { page, mark } => {
                let p = pdf.pages().get(*page).ok_or(EditError::Missing)?;
                let pid = p.raw().obj_id().ok_or(EditError::Unreadable)?;
                let to_user = p.initial_transform(false).to_kurbo().inverse();
                let num = annot::write(&mut sec, mark, pid.into(), &to_user, stamp);
                new_annots.entry(*page).or_default().push(num);
            }
            Change::Text { field, value, look } => {
                form::set_text(&mut sec, &pdf, *field, value, look)?
            }
            Change::Check { field, on } => form::set_check(&mut sec, &pdf, *field, *on)?,
            Change::Radio { field } => form::set_radio(&mut sec, &pdf, *field)?,
            Change::Remove { page, id } => gone.entry(*page).or_default().push(*id),
            Change::Place { page, id, to } => place::set(&mut sec, &pdf, (*page, *id), *to, stamp)?,
        }
    }
    let pages: BTreeSet<usize> = new_annots.keys().chain(gone.keys()).copied().collect();
    for page in pages {
        let add = new_annots.remove(&page).unwrap_or_default();
        let drop = gone.remove(&page).unwrap_or_default();
        set_annots(&mut sec, &pdf, page, &add, &drop)?;
    }
    layer::finish((**bytes).as_ref(), sec, &tail)
}

/// A page point (the reader's coordinates) in user space.
pub(crate) fn user(to_user: &Affine, p: (f32, f32)) -> (f64, f64) {
    let q = *to_user * Point::new(f64::from(p.0), f64::from(p.1));
    (q.x, q.y)
}

/// An array's raw text (with or without its brackets: the reader hands an array over without
/// them) with more elements at its end.
fn extend_array(old: &[u8], more: &str) -> Option<Vec<u8>> {
    let mut out = b"[".to_vec();
    for (item, _) in raw::items(old)? {
        out.push(b' ');
        out.extend_from_slice(item);
    }
    out.extend_from_slice(more.as_bytes());
    out.extend_from_slice(b" ]");
    Some(out)
}

/// The page's `/Annots` without `drop` (and their pop-ups) and with `add` at the end: the
/// array object rewritten when the page names one, else the page itself.
fn set_annots(
    sec: &mut Section,
    pdf: &Pdf,
    page: usize,
    add: &[u32],
    drop: &[FieldId],
) -> Result<(), EditError> {
    let bad = EditError::Unreadable;
    let p = pdf.pages().get(page).ok_or(EditError::Missing)?;
    let dict = p.raw();
    let id = dict.obj_id().ok_or(bad)?;
    let whole = dict.get_ref(b"Annots");
    let old: &[u8] = match whole {
        Some(r) => pdf.xref().get::<Array<'_>>(r.into()).ok_or(bad)?.data(),
        None => raw::value(dict.data(), b"Annots").unwrap_or(b"[]"),
    };
    let mut drop = drop.to_vec();
    let asked = drop.len();
    let mut found = 0;
    for i in 0..asked {
        let of = ObjectIdentifier::new(drop[i].num, drop[i].gen);
        let note = pdf.xref().get::<Dict<'_>>(of);
        drop.extend(note.and_then(|n| n.get_ref(b"Popup")).map(FieldId::from));
    }
    let mut array = b"[".to_vec();
    for (item, r) in raw::items(old).ok_or(bad)? {
        if let Some(at) = r.and_then(|r| drop.iter().position(|d| *d == FieldId::from(r))) {
            found += usize::from(at < asked);
            continue;
        }
        array.push(b' ');
        array.extend_from_slice(item);
    }
    if found < asked {
        return Err(EditError::Missing);
    }
    for n in add {
        let _ = write!(Head(&mut array), " {n} 0 R");
    }
    array.extend_from_slice(b" ]");
    match whole {
        Some(r) => sec.object(r, &array),
        None => {
            let body = raw::rewrite(dict.data(), &[(b"Annots", &array)], &[]).ok_or(bad)?;
            sec.object(id.into(), &body);
        }
    }
    Ok(())
}

/// What the end of the file says: where its last cross-reference section starts, whether
/// that is a stream, and the trailer entries an update repeats.
struct Tail {
    prev: usize,
    stream: bool,
    size: u32,
    keep: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Tail {
    fn read(bytes: &[u8]) -> Result<Tail, EditError> {
        let bad = EditError::Unreadable;
        let from = bytes.len().saturating_sub(2048);
        let at = raw::rfind(&bytes[from..], b"startxref").ok_or(bad)? + from + 9;
        let digits: String = bytes[at..]
            .iter()
            .skip_while(|b| b.is_ascii_whitespace())
            .take_while(|b| b.is_ascii_digit())
            .map(|&b| char::from(b))
            .collect();
        let prev: usize = digits.parse().map_err(|_| bad)?;
        let section = bytes.get(prev..).ok_or(bad)?;
        let section = &section[section
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .count()..];
        let (stream, dict_at) = if section.starts_with(b"xref") {
            (false, raw::find(section, b"trailer").ok_or(bad)? + 7)
        } else {
            let head = &section[..section.len().min(64)];
            (true, raw::find(head, b"obj").ok_or(bad)? + 3)
        };
        let mut r = Reader::new(&section[dict_at..]);
        r.skip_white_spaces_and_comments();
        let dict = r.read_without_context::<Dict<'_>>().ok_or(bad)?;
        if dict.contains_key(b"Encrypt") {
            return Err(EditError::Encrypted);
        }
        let size = dict.get::<u32>(b"Size").filter(|n| *n <= MOST_OBJECTS);
        let size = size.ok_or(bad)?;
        dict.get_ref(b"Root").ok_or(bad)?;
        let keep = raw::entries(dict.data())
            .ok_or(bad)?
            .into_iter()
            .filter(|(k, _)| matches!(k.as_slice(), b"Root" | b"Info" | b"ID"))
            .map(|(k, v)| (k, v.to_vec()))
            .collect();
        Ok(Tail {
            prev,
            stream,
            size,
            keep,
        })
    }

    /// The object the trailer names as `key`.
    fn named(&self, key: &[u8]) -> Option<ObjRef> {
        let entry = self.keep.iter().find(|(k, _)| k == key);
        entry.and_then(|(_, v)| *raw::items(v)?.first().map(|(_, r)| r)?)
    }

    /// The trailer entries of the update (without `/Size` and the stream's own).
    fn entries(&self, size: u32) -> Vec<u8> {
        let mut out = format!("/Size {size} /Prev {}", self.prev).into_bytes();
        for (k, v) in &self.keep {
            out.push(b' ');
            raw::name(&mut out, k);
            out.push(b' ');
            out.extend_from_slice(v);
        }
        out
    }
}

/// The appended section under construction.
pub(crate) struct Section {
    /// Where the section starts in the new file.
    base: usize,
    pub(crate) out: Vec<u8>,
    /// The next free object number.
    next: u32,
    /// Object number → (generation, offset in the new file).
    written: BTreeMap<u32, (i32, usize)>,
}

impl Section {
    /// A new object number.
    pub(crate) fn alloc(&mut self) -> u32 {
        let n = self.next;
        self.next += 1;
        n
    }

    /// Writes object `id` with the raw body `body`.
    pub(crate) fn object(&mut self, id: ObjRef, body: &[u8]) {
        self.written
            .insert(id.obj_number, (id.gen_number, self.base + self.out.len()));
        let _ = writeln!(
            Head(&mut self.out),
            "{} {} obj",
            id.obj_number,
            id.gen_number
        );
        self.out.extend_from_slice(body);
        self.out.extend_from_slice(b"\nendobj\n");
    }

    /// Writes a stream object: `dict` holds its entries without `/Length`.
    pub(crate) fn stream(&mut self, num: u32, dict: &str, data: &[u8]) {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.object(ObjRef::new(num, 0), &body);
    }

    /// Runs of consecutive object numbers: (first, entries).
    fn runs(&self) -> Vec<(u32, Vec<(i32, usize)>)> {
        let mut runs: Vec<(u32, Vec<(i32, usize)>)> = Vec::new();
        for (&n, &e) in &self.written {
            match runs.last_mut() {
                Some((first, list)) if *first + list.len() as u32 == n => list.push(e),
                _ => runs.push((n, vec![e])),
            }
        }
        runs
    }

    /// A classic cross-reference table and trailer (§7.5.4, §7.5.5).
    fn xref_table(&mut self, tail: &Tail) {
        let at = self.base + self.out.len();
        let mut x = String::from("xref\n");
        for (first, list) in self.runs() {
            let _ = writeln!(x, "{first} {}", list.len());
            for (gen, off) in list {
                let _ = write!(x, "{off:010} {:05} n\r\n", gen.clamp(0, 65535));
            }
        }
        self.out.extend_from_slice(x.as_bytes());
        self.out.extend_from_slice(b"trailer\n<< ");
        self.out.extend_from_slice(&tail.entries(self.next));
        let _ = write!(Head(&mut self.out), " >>\nstartxref\n{at}\n%%EOF\n");
    }

    /// A cross-reference stream (§7.5.8), uncompressed: type 1, offset in 4 bytes,
    /// generation in 2.
    fn xref_stream(&mut self, tail: &Tail) -> Result<(), EditError> {
        let num = self.alloc();
        let at = self.base + self.out.len();
        self.written.insert(num, (0, at));
        let mut data = Vec::new();
        let mut index = String::new();
        for (first, list) in self.runs() {
            let _ = write!(index, "{first} {} ", list.len());
            for (gen, off) in list {
                let off = u32::try_from(off).map_err(|_| EditError::Unreadable)?;
                data.push(1);
                data.extend_from_slice(&off.to_be_bytes());
                data.extend_from_slice(&(gen.clamp(0, 65535) as u16).to_be_bytes());
            }
        }
        let entries = String::from_utf8_lossy(&tail.entries(self.next)).into_owned();
        let dict = format!(
            "/Type /XRef {entries} /W [1 4 2] /Index [{}]",
            index.trim_end()
        );
        self.stream(num, &dict, &data);
        let _ = write!(Head(&mut self.out), "startxref\n{at}\n%%EOF\n");
        Ok(())
    }
}

/// `write!` into a byte buffer.
struct Head<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for Head<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

impl From<ObjectIdentifier> for FieldId {
    fn from(id: ObjectIdentifier) -> FieldId {
        FieldId {
            num: id.obj_number,
            gen: id.gen_number,
        }
    }
}

impl From<ObjRef> for FieldId {
    fn from(r: ObjRef) -> FieldId {
        FieldId {
            num: r.obj_number,
            gen: r.gen_number,
        }
    }
}
