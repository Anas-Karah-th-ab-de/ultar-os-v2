//! Parts of a page blacked out for good. The page is drawn, the boxes are painted black on the
//! picture, and the picture takes the page's place; the words that were seen outside the boxes are
//! laid over it as hidden text ([`crate::hidden`]), so the page can still be searched. Then the
//! file is written anew with only what is still reachable: no earlier revision, no text or picture
//! of the old page is in it any more. That is why this is no incremental update.
//!
//! What goes with a blacked page: its links, notes and form fields (what they showed is on the
//! picture), the values of fields that stood nowhere else, and the pictures and fonts only it used,
//! also where the pages share their resources ([`drawn`]). What goes with the document: the
//! structure tree (it may repeat the text of any page), the XFA copy of a form, digital
//! signatures, which no longer hold for the new file, and what else may say it all once more where
//! no page shows it: attached files (an invoice carries itself as XML), the private data of the
//! program that made it, its XMP description. A bookmark or a property of the document that repeats
//! a blacked word says it no more.
//!
//! The written file is opened again before it is handed over ([`gone`]): a box that is not black,
//! or a word that can still be read in one, is an error and no file.

mod drawn;
mod shot;

use super::{raw, EditError, Tail};
use crate::hidden::{self, HiddenLine, HiddenWord};
use crate::pdf::{bytes_text, Line, PdfDoc, Whole, Word};
use drawn::Drawn;
use hayro::hayro_syntax::object::{Array, Dict, ObjRef, Object, ObjectIdentifier, Stream};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use shot::Shot;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

/// Deepest nesting of dictionaries and arrays followed, and most objects of a file.
const DEPTH: usize = 64;
const OBJECTS: usize = 2_000_000;
/// Entries of the catalog and of the form that say more than the pages do.
const DROPPED: [&[u8]; 10] = [
    b"StructTreeRoot",
    b"MarkInfo",
    b"Perms",
    b"DSS",
    b"XFA",
    b"SigFlags",
    b"EmbeddedFiles",
    b"Collection",
    b"PieceInfo",
    b"Metadata",
];
/// Files that belong to something, in the dictionary of a page, the catalog and others. (Resources
/// may call a font so, but a dictionary of them has no type.)
const FILES: &[u8] = b"AF";
/// What stands in a bookmark for a title that repeats a blacked word: three blocks.
const TITLE: &[u8] = b"<FEFF258825882588>";
/// The properties of the document that may, and the shortest word that counts in them: they belong
/// to no page.
const PROPERTIES: [&[u8]; 3] = [b"Title", b"Subject", b"Keywords"];
const LONG: usize = 4;

/// What is blacked out on one page.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Blackout {
    /// The page, from 0.
    pub page: usize,
    /// The boxes (x0, y0, x1, y1) in the reader's points.
    pub boxes: Vec<[f32; 4]>,
}

/// The box a word is seen in: from below its baseline up to its tallest letters.
pub fn ink(word: &Word) -> [f32; 4] {
    let high = word.y1 - word.y0;
    [
        word.x0,
        word.y0 - high * 0.22,
        word.x1,
        word.y0 + high * 0.8,
    ]
}

/// An object of the new file.
enum Body {
    Plain(Vec<u8>),
    /// The entries of its dictionary without `/Length`, and its data.
    Stream(Vec<u8>, Vec<u8>),
}

/// The document `bytes` with what lies under the boxes of `pages` gone: a new file.
pub fn redact<B: Whole>(bytes: &Arc<B>, pages: &[Blackout]) -> Result<Vec<u8>, EditError> {
    let bad = EditError::Unreadable;
    let tail = Tail::read((**bytes).as_ref())?;
    let pdf = Pdf::new(Arc::clone(bytes)).map_err(|_| bad)?;
    let doc = PdfDoc::open_whole(Arc::clone(bytes), "").map_err(|_| bad)?;
    let mut new = New {
        pdf: &pdf,
        next: tail.size,
        gone: BTreeSet::new(),
        said: BTreeSet::new(),
        told: BTreeSet::new(),
        info: tail.named(b"Info").map(ObjectIdentifier::from),
        written: BTreeMap::new(),
    };
    for blackout in pages {
        new.page(&doc, blackout)?;
        new.repeated(&doc, blackout);
    }
    new.fields_without_places();
    new.shown_nowhere_else(pages);
    new.reachable(&tail)?;
    let out = new.file(&tail);
    match gone(&out, pages) {
        true => Ok(out),
        false => Err(bad),
    }
}

/// Whether nothing is left of what lay under the boxes in the file `bytes`: every box is black
/// where the page is drawn, and no word can be read in it.
pub fn gone(bytes: &[u8], pages: &[Blackout]) -> bool {
    let Ok(doc) = PdfDoc::open(bytes.to_vec()) else {
        return false;
    };
    let page = |b: &Blackout| {
        let words = doc.page_words(b.page);
        let read = words
            .iter()
            .any(|w| b.boxes.iter().any(|r| meet(r, &ink(w))));
        !read && Shot::of(&doc, b.page, 72).is_some_and(|s| b.boxes.iter().all(|r| s.black(r)))
    };
    pages.iter().all(page)
}

/// Whether two boxes (x0, y0, x1, y1) share more than an edge.
fn meet(a: &[f32; 4], b: &[f32; 4]) -> bool {
    const EDGE: f32 = 0.1;
    let along = a[0] + EDGE < b[2] && b[0] + EDGE < a[2];
    along && a[1] + EDGE < b[3] && b[1] + EDGE < a[3]
}

/// The words of `lines` that stand outside every box and can be seen on the picture, as hidden
/// text at their places. (Text another program painted over is not taken along.)
fn kept(lines: &[Line], boxes: &[[f32; 4]], shot: &Shot) -> Vec<HiddenLine> {
    let mut out = Vec::new();
    for line in lines {
        let (long, high) = (line.x1 - line.x0, line.y1 - line.y0);
        // (a line that stands or slants has words that are not as high as it is)
        let level = |w: &Word| w.y1 - w.y0 > high * 0.5;
        if long <= 0.0 || high <= 0.0 || !line.words.iter().all(level) {
            continue;
        }
        let clear = |w: &&Word| {
            let ink = ink(w);
            !boxes.iter().any(|r| meet(r, &ink)) && shot.shows(&ink)
        };
        let word = |w: &Word| HiddenWord {
            text: w.text.clone(),
            from: (w.x0 - line.x0) / long,
            to: (w.x1 - line.x0) / long,
        };
        let words: Vec<HiddenWord> = line.words.iter().filter(clear).map(word).collect();
        if !words.is_empty() {
            out.push(HiddenLine {
                words,
                at: (line.x0, line.y0 - high * 0.2),
                size: (long, high),
                turn: 0.0,
            });
        }
    }
    out
}

/// The words of `text` in small letters, without the marks around them.
fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).map(str::to_lowercase)
}

/// The new file under construction.
struct New<'a> {
    pdf: &'a Pdf,
    /// The next free object number.
    next: u32,
    /// Objects that are not taken over: what stood on a blacked page.
    gone: BTreeSet<ObjectIdentifier>,
    /// The blacked words.
    said: BTreeSet<String>,
    /// Bookmarks that repeat one of them.
    told: BTreeSet<ObjectIdentifier>,
    /// The properties of the document.
    info: Option<ObjectIdentifier>,
    /// The objects written, by number and generation.
    written: BTreeMap<(u32, i32), Body>,
}

impl New<'_> {
    fn add(&mut self, body: Body) -> u32 {
        let num = self.next;
        self.next += 1;
        self.written.insert((num, 0), body);
        num
    }

    /// Puts the picture of a page with its boxes black in the place of the page.
    fn page(&mut self, doc: &PdfDoc, blackout: &Blackout) -> Result<(), EditError> {
        let bad = EditError::Unreadable;
        let page = self.pdf.pages().get(blackout.page);
        let dict = page.ok_or(EditError::Missing)?.raw();
        let id = dict.obj_id().ok_or(bad)?;
        let parent = raw::value(dict.data(), b"Parent").ok_or(bad)?;
        for note in dict.get::<Array<'_>>(b"Annots").into_iter() {
            let items = raw::items(note.data()).ok_or(bad)?;
            let named = items.into_iter().filter_map(|(_, r)| r);
            self.gone.extend(named.map(ObjectIdentifier::from));
        }
        let (w, h) = doc.page_size(blackout.page);
        let mut shot = Shot::of(doc, blackout.page, shot::DPI).ok_or(bad)?;
        for r in &blackout.boxes {
            shot.blacken(r);
        }
        let words = kept(&doc.seen_lines(blackout.page), &blackout.boxes, &shot);
        let (entries, data) = shot.packed().ok_or(bad)?;
        let picture = self.add(Body::Stream(entries.into_bytes(), data));
        let mut ops = format!("q {w:.3} 0 0 {h:.3} 0 0 cm /P Do Q\n");
        let mut fonts = String::new();
        if !words.is_empty() {
            ops.push_str(&hidden::draw(&words, "H", Affine::IDENTITY));
            let first = self.next;
            for (dict, data) in hidden::font(first) {
                self.add(match data {
                    Some(data) => Body::Stream(dict.into_bytes(), data),
                    None => Body::Plain(format!("<< {dict} >>").into_bytes()),
                });
            }
            fonts = format!("/Font << /H {first} 0 R >> ");
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(ops.as_bytes(), 6);
        let content = self.add(Body::Stream(b"/Filter /FlateDecode".to_vec(), packed));
        let mut body = b"<< /Type /Page /Parent ".to_vec();
        body.extend_from_slice(parent);
        body.extend_from_slice(
            format!(
                " /MediaBox [0 0 {w:.3} {h:.3}] /CropBox [0 0 {w:.3} {h:.3}] /Rotate 0 \
                 /Resources << {fonts}/XObject << /P {picture} 0 R >> >> /Contents {content} 0 R >>"
            )
            .as_bytes(),
        );
        let num = (id.obj_number, id.gen_number);
        self.written.insert(num, Body::Plain(body));
        Ok(())
    }

    /// The words under the boxes, and the bookmarks to this page (or to nobody knows where) that
    /// repeat one of them.
    fn repeated(&mut self, doc: &PdfDoc, blackout: &Blackout) {
        let words = doc.page_words(blackout.page);
        let under = |w: &&Word| blackout.boxes.iter().any(|r| meet(r, &ink(w)));
        let under = words.iter().filter(under).flat_map(|w| words_of(&w.text));
        let under: BTreeSet<String> = under.collect();
        for item in doc.bookmarks(OBJECTS) {
            let here = item.page.is_none_or(|p| p == blackout.page);
            if here && words_of(&item.title).any(|w| under.contains(&w)) {
                self.told.insert(item.id);
            }
        }
        self.said.extend(under);
    }

    /// Whether the property `key` of the document repeats a blacked word (one so short that it
    /// says nothing does not count, a number does).
    fn repeats(&self, info: &Dict<'_>, key: &[u8]) -> bool {
        use hayro::hayro_syntax::object::String as Text;
        let counts = |w: &str| w.chars().count() >= LONG || w.contains(char::is_numeric);
        let text = info.get::<Text<'_>>(key).map(|t| bytes_text(t.as_bytes()));
        let mut words = words_of(text.as_deref().unwrap_or_default());
        words.any(|w| counts(&w) && self.said.contains(&w))
    }

    /// The bookmark or the properties `id` without what repeats a blacked word.
    fn silent(&self, d: &Dict<'_>, id: ObjectIdentifier) -> Option<Vec<u8>> {
        if self.told.contains(&id) {
            return raw::rewrite(d.data(), &[(b"Title", TITLE)], &[]);
        }
        let keys = PROPERTIES.into_iter();
        let drop: Vec<&[u8]> = keys.filter(|key| self.repeats(d, key)).collect();
        raw::rewrite(d.data(), &[], &drop)
    }

    /// The pictures, forms, patterns and fonts only blacked pages draw with.
    fn shown_nowhere_else(&mut self, pages: &[Blackout]) {
        let (mut here, mut elsewhere) = (Drawn::new(self.pdf), Drawn::new(self.pdf));
        for (i, page) in self.pdf.pages().iter().enumerate() {
            match pages.iter().any(|b| b.page == i) {
                true => here.page(page.raw()),
                false => elsewhere.page(page.raw()),
            }
        }
        elsewhere.fields();
        self.gone.extend(here.but(&elsewhere));
    }

    /// A field whose places are all on blacked pages goes with them: it holds what stood there.
    fn fields_without_places(&mut self) {
        let mut look: Vec<ObjectIdentifier> = self.gone.iter().copied().collect();
        while let Some(id) = look.pop() {
            let xref = self.pdf.xref();
            let Some(parent) = xref.get::<Dict<'_>>(id).and_then(|d| d.get_ref(b"Parent")) else {
                continue;
            };
            let parent = ObjectIdentifier::from(parent);
            let kids = xref.get::<Dict<'_>>(parent);
            let kids = kids.and_then(|d| d.get::<Array<'_>>(b"Kids"));
            let kids = kids.and_then(|k| raw::items(k.data()).map(|i| self.all_gone(&i)));
            if kids == Some(true) && self.gone.insert(parent) {
                look.push(parent);
            }
        }
    }

    fn all_gone(&self, items: &[(&[u8], Option<ObjRef>)]) -> bool {
        let gone = |r: ObjRef| self.gone.contains(&r.into());
        items.iter().all(|(_, r)| r.is_some_and(gone))
    }

    /// Takes over every object the catalog and the document's information lead to.
    fn reachable(&mut self, tail: &Tail) -> Result<(), EditError> {
        let bad = EditError::Unreadable;
        let mut look: Vec<ObjRef> = Vec::new();
        for (key, value) in &tail.keep {
            if matches!(key.as_slice(), b"Root" | b"Info") {
                look.extend(
                    raw::items(value)
                        .ok_or(bad)?
                        .into_iter()
                        .filter_map(|(_, r)| r),
                );
            }
        }
        // what was put in place of the pages, with all it names
        for body in self.written.values() {
            let (Body::Plain(raw) | Body::Stream(raw, _)) = body;
            references(raw, &mut look, 0);
        }
        while let Some(r) = look.pop() {
            let key = (r.obj_number, r.gen_number);
            if self.written.contains_key(&key) || self.gone.contains(&r.into()) {
                continue;
            }
            if self.written.len() >= OBJECTS {
                return Err(bad);
            }
            // (a reference to nothing stands for null, §7.3.10)
            let Some(body) = self.take(r.into()) else {
                continue;
            };
            let (Body::Plain(raw) | Body::Stream(raw, _)) = &body;
            references(raw, &mut look, 0);
            self.written.insert(key, body);
        }
        Ok(())
    }

    /// Object `id` as it goes into the new file.
    fn take(&self, id: ObjectIdentifier) -> Option<Body> {
        let clean = |raw: &[u8]| self.clean(raw, 0);
        let object = self.pdf.xref().get::<Object<'_>>(id)?;
        Some(match object {
            Object::Stream(s) => self.take_stream(&s)?,
            Object::Dict(d) if self.told.contains(&id) || self.info == Some(id) => {
                Body::Plain(clean(&self.silent(&d, id)?)?)
            }
            Object::Dict(d) => Body::Plain(clean(d.data())?),
            Object::Array(a) => {
                let mut raw = b"[".to_vec();
                raw.extend_from_slice(a.data());
                raw.push(b']');
                Body::Plain(clean(&raw)?)
            }
            Object::Name(n) => {
                let mut out = Vec::new();
                raw::name(&mut out, n.as_ref());
                Body::Plain(out)
            }
            Object::String(s) => {
                let mut out = String::from("<");
                for b in s.as_bytes() {
                    let _ = write!(out, "{b:02X}");
                }
                out.push('>');
                Body::Plain(out.into_bytes())
            }
            Object::Number(n) => Body::Plain(raw::num(n.as_f64()).into_bytes()),
            Object::Boolean(b) => Body::Plain(b.to_string().into_bytes()),
            Object::Null(_) => Body::Plain(b"null".to_vec()),
        })
    }

    fn take_stream(&self, s: &Stream<'_>) -> Option<Body> {
        let dict = self.clean(s.dict().data(), 0)?;
        let mut entries = Vec::new();
        for (key, value) in raw::entries(&dict)? {
            if key != b"Length" {
                raw::name(&mut entries, &key);
                entries.push(b' ');
                entries.extend_from_slice(value);
                entries.push(b' ');
            }
        }
        Some(Body::Stream(entries, s.raw_data().into_owned()))
    }

    /// The raw text of a dictionary or an array without what is gone.
    fn clean(&self, value: &[u8], depth: usize) -> Option<Vec<u8>> {
        let gone = |item: &[u8]| {
            let r = raw::items(item).and_then(|i| i.first().and_then(|(_, r)| *r));
            r.is_some_and(|r| self.gone.contains(&r.into()))
        };
        let raw = value.trim_ascii();
        if depth > DEPTH {
            return None;
        }
        if raw.starts_with(b"<<") {
            let entries = raw::entries(raw)?;
            let signature = entries.iter().any(|(k, v)| k == b"FT" && *v == b"/Sig");
            let typed = entries.iter().any(|(k, _)| k == b"Type");
            let mut out = b"<<".to_vec();
            for (key, value) in entries {
                let drop = DROPPED.contains(&key.as_slice())
                    || signature && key == b"V"
                    || typed && key == FILES;
                if drop || !value.starts_with(b"[") && gone(value) {
                    continue;
                }
                out.push(b' ');
                raw::name(&mut out, &key);
                out.push(b' ');
                out.extend(self.clean(value, depth + 1)?);
            }
            out.extend_from_slice(b" >>");
            return Some(out);
        }
        if raw.starts_with(b"[") {
            let mut out = b"[".to_vec();
            for (item, _) in raw::items(raw)? {
                if item.starts_with(b"[") || !gone(item) {
                    out.push(b' ');
                    out.extend(self.clean(item, depth + 1)?);
                }
            }
            out.extend_from_slice(b" ]");
            return Some(out);
        }
        Some(raw.to_vec())
    }

    /// The file: every object once, a cross-reference table, a trailer.
    fn file(&self, tail: &Tail) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut places: BTreeMap<u32, (usize, i32)> = BTreeMap::new();
        for ((num, gen), body) in &self.written {
            places.insert(*num, (out.len(), *gen));
            out.extend_from_slice(format!("{num} {gen} obj\n").as_bytes());
            match body {
                Body::Plain(raw) => out.extend_from_slice(raw),
                Body::Stream(dict, data) => {
                    out.extend_from_slice(b"<< ");
                    out.extend_from_slice(dict);
                    let length = format!(" /Length {} >>\nstream\n", data.len());
                    out.extend_from_slice(length.as_bytes());
                    out.extend_from_slice(data);
                    out.extend_from_slice(b"\nendstream");
                }
            }
            out.extend_from_slice(b"\nendobj\n");
        }
        let at = out.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f\r\n", self.next);
        for num in 1..self.next {
            let _ = match places.get(&num) {
                Some((at, gen)) => write!(table, "{at:010} {gen:05} n\r\n"),
                None => write!(table, "0000000000 65535 f\r\n"),
            };
        }
        out.extend_from_slice(table.as_bytes());
        out.extend_from_slice(format!("trailer\n<< /Size {}", self.next).as_bytes());
        for (key, value) in &tail.keep {
            out.push(b' ');
            raw::name(&mut out, key);
            out.push(b' ');
            out.extend_from_slice(value);
        }
        out.extend_from_slice(format!(" >>\nstartxref\n{at}\n%%EOF\n").as_bytes());
        out
    }
}

/// Adds the references in the raw text of a value to `out`.
fn references(value: &[u8], out: &mut Vec<ObjRef>, depth: usize) {
    let raw = value.trim_ascii();
    if depth > DEPTH {
        return;
    }
    if raw.starts_with(b"<<") {
        for (_, value) in raw::entries(raw).unwrap_or_default() {
            references(value, out, depth + 1);
        }
        return;
    }
    for (item, r) in raw::items(raw).unwrap_or_default() {
        match r {
            Some(r) => out.push(r),
            None if item.starts_with(b"[") || item.starts_with(b"<<") => {
                references(item, out, depth + 1);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
