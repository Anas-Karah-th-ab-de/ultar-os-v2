//! Hidden text laid over pages that are pictures ([`crate::hidden`]): a scanned document that can
//! be searched and copied, with its pages unchanged to the eye. One incremental update like every
//! other change: the page gets one more content stream and the font of the hidden text.

use super::{begin, raw, EditError, Section, Tail};
use crate::hidden::{self, HiddenLine};
use crate::pdf::Whole;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::{Array, Dict, ObjRef, ObjectIdentifier};
use hayro::hayro_syntax::Pdf;
use std::sync::Arc;

/// Most levels of the page tree resources are looked for in.
const LEVELS: usize = 64;

/// The document `bytes` with hidden text on some of its pages (from 0).
pub fn lay_text<B: Whole>(
    bytes: &Arc<B>,
    pages: &[(usize, Vec<HiddenLine>)],
) -> Result<Vec<u8>, EditError> {
    let (tail, pdf, mut sec) = begin(bytes)?;
    let font = write_font(&mut sec);
    // the state the page leaves behind is not that of the text: what was there runs by itself
    let opening = sec.alloc();
    sec.stream(opening, "", b"q");
    for (page, lines) in pages {
        lay(&mut sec, &pdf, *page, lines, font, opening)?;
    }
    finish((**bytes).as_ref(), sec, &tail)
}

/// The file with the section at its end.
pub(super) fn finish(bytes: &[u8], mut sec: Section, tail: &Tail) -> Result<Vec<u8>, EditError> {
    if tail.stream {
        sec.xref_stream(tail)?;
    } else {
        sec.xref_table(tail);
    }
    let mut out = Vec::with_capacity(bytes.len() + sec.out.len());
    out.extend_from_slice(bytes);
    out.extend_from_slice(&sec.out);
    Ok(out)
}

/// Writes the font of the hidden text; its object number.
fn write_font(sec: &mut Section) -> u32 {
    let numbers: Vec<u32> = (0..hidden::OBJECTS).map(|_| sec.alloc()).collect();
    let objects = hidden::font(numbers[0]);
    for (num, (dict, data)) in numbers.iter().zip(objects) {
        match data {
            Some(data) => sec.stream(*num, &dict, &data),
            None => sec.object(ObjRef::new(*num, 0), format!("<< {dict} >>").as_bytes()),
        }
    }
    numbers[0]
}

fn lay(
    sec: &mut Section,
    pdf: &Pdf,
    page: usize,
    lines: &[HiddenLine],
    font: u32,
    opening: u32,
) -> Result<(), EditError> {
    let bad = EditError::Unreadable;
    let p = pdf.pages().get(page).ok_or(EditError::Missing)?;
    let dict = p.raw();
    let id = dict.obj_id().ok_or(bad)?;
    let resources = resources(pdf, dict).unwrap_or_else(|| b"<< >>".to_vec());
    let fonts = entry_dict(pdf, &resources, b"Font").unwrap_or_else(|| b"<< >>".to_vec());
    // a name no font of the page has
    let taken = |name: &str| raw::value(&fonts, name.as_bytes()).is_some();
    let names = (0..).map(|i| format!("UltarHidden{i}"));
    let name = names.into_iter().find(|n| !taken(n)).unwrap_or_default();
    let to_user = p.initial_transform(false).to_kurbo().inverse();
    let text = sec.alloc();
    let ops = format!("\nQ\n{}", hidden::draw(lines, &name, to_user));
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(ops.as_bytes(), 6);
    sec.stream(text, "/Filter /FlateDecode", &packed);
    let mut contents = format!("[{opening} 0 R").into_bytes();
    for item in streams(pdf, dict).ok_or(bad)? {
        contents.push(b' ');
        contents.extend_from_slice(&item);
    }
    contents.extend_from_slice(format!(" {text} 0 R]").as_bytes());
    let font = format!("{font} 0 R");
    let fonts = raw::rewrite(&fonts, &[(name.as_bytes(), font.as_bytes())], &[]).ok_or(bad)?;
    let resources = raw::rewrite(&resources, &[(b"Font", &fonts)], &[]).ok_or(bad)?;
    let set: [(&[u8], &[u8]); 2] = [(b"Contents", &contents), (b"Resources", &resources)];
    let body = raw::rewrite(dict.data(), &set, &[]).ok_or(bad)?;
    sec.object(id.into(), &body);
    Ok(())
}

/// The references to the content streams of a page, in order.
fn streams(pdf: &Pdf, page: &Dict<'_>) -> Option<Vec<Vec<u8>>> {
    let Some(value) = raw::value(page.data(), b"Contents") else {
        return Some(Vec::new());
    };
    let array = match page.get_ref(b"Contents") {
        Some(r) => pdf.xref().get::<Array<'_>>(r.into()),
        None => None,
    };
    let items = match (&array, value.trim_ascii().starts_with(b"[")) {
        (Some(array), _) => raw::items(array.data())?,
        (None, true) => raw::items(value)?,
        // one stream, named by its reference
        (None, false) => return Some(vec![value.to_vec()]),
    };
    Some(items.into_iter().map(|(item, _)| item.to_vec()).collect())
}

/// The resources a page draws with: its own or those it takes from the page tree.
pub(super) fn resources(pdf: &Pdf, page: &Dict<'_>) -> Option<Vec<u8>> {
    let mut node = page.clone();
    for _ in 0..LEVELS {
        if let Some(own) = entry_dict(pdf, node.data(), b"Resources") {
            return Some(own);
        }
        let parent: ObjectIdentifier = node.get_ref(b"Parent")?.into();
        node = pdf.xref().get::<Dict<'_>>(parent)?;
    }
    None
}

/// The raw text of a dictionary that is an entry of the dictionary `raw`, whether it stands there
/// or is named.
pub(super) fn entry_dict(pdf: &Pdf, raw: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let value = raw::value(raw, key)?;
    let named = raw::items(value)?.first().and_then(|(_, r)| *r);
    match named {
        Some(r) => Some(pdf.xref().get::<Dict<'_>>(r.into())?.data().to_vec()),
        None => value
            .trim_ascii()
            .starts_with(b"<<")
            .then(|| value.to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidden::HiddenWord;
    use crate::pdf::PdfDoc;
    use crate::pdfout::Pdf as Writer;

    fn line(words: &[(&str, f32, f32)], at: (f32, f32), turn: f32) -> HiddenLine {
        let word = |(text, from, to): &(&str, f32, f32)| HiddenWord {
            text: (*text).to_owned(),
            from: *from,
            to: *to,
        };
        HiddenLine {
            words: words.iter().map(word).collect(),
            at,
            size: (200.0, 20.0),
            turn,
        }
    }

    /// Two pages that are pictures: grey with a black bar.
    fn scan() -> Arc<Vec<u8>> {
        let mut pdf = Writer::new();
        for _ in 0..2 {
            let p = pdf.add_page(400.0, 300.0);
            let page = pdf.page(p).unwrap_or_else(|| unreachable!());
            page.fill_rect(0.0, 0.0, 400.0, 300.0, [200, 200, 200]);
            page.fill_rect(100.0, 80.0, 200.0, 20.0, [0, 0, 0]);
        }
        Arc::new(pdf.finish())
    }

    #[test]
    fn a_scanned_page_can_be_searched_and_looks_as_before() {
        let before = scan();
        let latin = line(
            &[("Rechnung", 0.0, 0.5), ("4711", 0.6, 1.0)],
            (100.0, 200.0),
            0.0,
        );
        let arabic = line(
            &[("مرحبا", 0.6, 1.0), ("بكم", 0.2, 0.5)],
            (100.0, 100.0),
            0.0,
        );
        let after = lay_text(&before, &[(1, vec![latin, arabic])]).unwrap_or_default();
        assert!(after.starts_with(&before), "one update at the end");
        let (old, new) = (PdfDoc::open(before.to_vec()), PdfDoc::open(after));
        let (Ok(old), Ok(new)) = (old, new) else {
            panic!("both open");
        };
        assert_eq!(new.page_text(1), "Rechnung 4711\n\nمرحبا بكم\n");
        assert_eq!(new.page_text(0), "");
        assert!(new.seen_lines(1).is_empty(), "nobody sees it");
        let words = new.page_words(1);
        let near = |a: f32, b: f32| (a - b).abs() < 0.6;
        assert_eq!(words[0].text, "Rechnung");
        assert!(
            near(words[0].x0, 100.0) && near(words[0].x1, 200.0),
            "{words:?}"
        );
        assert!(
            near(words[0].y0, 204.0) && near(words[0].y1, 224.0),
            "{words:?}"
        );
        assert_eq!(words[2].text, "مرحبا");
        assert!(
            near(words[2].x0, 220.0) && near(words[2].x1, 300.0),
            "{words:?}"
        );
        let picture = |d: &PdfDoc| d.render_at(1, 1.0).map(|i| i.rgba);
        assert_eq!(picture(&old), picture(&new), "the page looks as before");
    }

    #[test]
    fn slanted_lines_are_read_in_their_direction() {
        let turn = 3.0f32.to_radians();
        let slant = |text: [&str; 3], y: f32| {
            let words = [
                (text[0], 0.0, 0.3),
                (text[1], 0.4, 0.6),
                (text[2], 0.7, 1.0),
            ];
            line(&words, (100.0, y), turn)
        };
        let lines = vec![
            slant(["zweite", "Zeile", "hier"], 160.0),
            slant(["erste", "Zeile", "oben"], 200.0),
        ];
        let laid = lay_text(&scan(), &[(0, lines)]).unwrap_or_default();
        let Ok(doc) = PdfDoc::open(laid) else {
            panic!("it opens");
        };
        let read: Vec<String> = doc.page_lines(0).into_iter().map(|l| l.text).collect();
        assert_eq!(read, ["erste Zeile oben", "zweite Zeile hier"]);
        // the box around a word at the end lies higher: the line rises
        let words = doc.page_words(0);
        assert!(words[2].y0 > words[0].y0 + 5.0, "{words:?}");
    }

    /// The document with one more entry in the dictionary of its first page.
    fn with_entry(bytes: &Arc<Vec<u8>>, key: &[u8], value: &[u8]) -> Arc<Vec<u8>> {
        let changed = || {
            let (tail, pdf, mut sec) = begin(bytes).ok()?;
            let page = pdf.pages().first()?.raw().clone();
            let body = raw::rewrite(page.data(), &[(key, value)], &[])?;
            sec.object(page.obj_id()?.into(), &body);
            finish(bytes, sec, &tail).ok()
        };
        Arc::new(changed().unwrap_or_default())
    }

    #[test]
    fn a_page_shown_turned_takes_the_text_where_it_is_seen() {
        let page = with_entry(&scan(), b"Rotate", b"90");
        let lines = vec![line(&[("oben", 0.0, 0.5)], (50.0, 350.0), 0.0)];
        let laid = lay_text(&page, &[(0, lines)]).unwrap_or_default();
        let Ok(doc) = PdfDoc::open(laid) else {
            panic!("it opens");
        };
        assert_eq!(doc.page_size(0), (300.0, 400.0), "shown upright");
        let words = doc.page_words(0);
        assert_eq!(words.len(), 1);
        assert!((words[0].x0 - 50.0).abs() < 0.6, "{words:?}");
        assert!((words[0].y0 - 354.0).abs() < 0.6, "{words:?}");
    }

    #[test]
    fn a_page_can_take_text_twice() {
        // the second time its content is an array and its fonts hold the one of the first
        let one = vec![line(&[("eins", 0.0, 0.5)], (50.0, 200.0), 0.0)];
        let two = vec![line(&[("zwei", 0.0, 0.5)], (50.0, 100.0), 0.0)];
        let once = Arc::new(lay_text(&scan(), &[(0, one)]).unwrap_or_default());
        let twice = lay_text(&once, &[(0, two)]).unwrap_or_default();
        let Ok(doc) = PdfDoc::open(twice) else {
            panic!("it opens");
        };
        let read: Vec<String> = doc.page_lines(0).into_iter().map(|l| l.text).collect();
        assert_eq!(read, ["eins", "zwei"]);
        assert_eq!(
            lay_text(&scan(), &[(7, Vec::new())]),
            Err(EditError::Missing)
        );
    }
}
