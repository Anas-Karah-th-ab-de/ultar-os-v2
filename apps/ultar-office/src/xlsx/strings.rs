//! The texts of a workbook (`xl/sharedStrings.xml`): each stands there once, and a cell names its
//! number. So a sheet stays small enough to be read again however many of its cells hold text.

use super::local;
use super::package::{archive, broken, open, Package};
use crate::docx::esc;
use crate::sheet::{literal, Value, Workbook};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;

/// The part of the file.
pub(super) const PART: &str = "xl/sharedStrings.xml";

/// The texts of a file, one behind the other.
#[derive(Default)]
pub(super) struct Texts {
    all: String,
    /// Where each ends.
    ends: Vec<u32>,
}

impl Texts {
    /// The text with the number `n`.
    pub(super) fn get(&self, n: usize) -> Option<&str> {
        let end = *self.ends.get(n)? as usize;
        let from = match n {
            0 => 0,
            n => self.ends[n - 1] as usize,
        };
        self.all.get(from..end)
    }

    fn end(&mut self) {
        // (a part has at most 256 MiB, and a reference is longer than its character)
        self.ends.push(self.all.len() as u32);
    }

    /// The texts of the workbook in `bytes`: none when it has no such part. A part that cannot be
    /// read is an error – its texts would be missing in the cells without a word.
    pub(super) fn read(bytes: &[u8]) -> Result<Texts, String> {
        let mut file = archive(bytes)?;
        let Some(part) = open(&mut file, PART)? else {
            return Ok(Texts::default());
        };
        let mut r = Reader::from_reader(part);
        let (mut texts, mut buf) = (Texts::default(), Vec::new());
        let (mut in_si, mut in_t, mut in_rph) = (false, false, false);
        loop {
            match r.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => match local(e.name().as_ref()) {
                    b"si" => in_si = true,
                    b"t" if in_si && !in_rph => in_t = true,
                    b"rPh" => in_rph = true,
                    _ => {}
                },
                Ok(Event::Empty(e)) if local(e.name().as_ref()) == b"si" => texts.end(),
                Ok(Event::Text(t)) if in_t => texts.all.push_str(&crate::xml_text::text(&t)),
                Ok(Event::GeneralRef(g)) if in_t => {
                    texts.all.push_str(&crate::xml_text::reference(&g));
                }
                Ok(Event::End(e)) => match local(e.name().as_ref()) {
                    b"t" => in_t = false,
                    b"rPh" => in_rph = false,
                    b"si" => {
                        in_si = false;
                        texts.end();
                    }
                    _ => {}
                },
                Ok(Event::Eof) => return Ok(texts),
                Err(e) => return Err(broken(PART, &e)),
                _ => {}
            }
            buf.clear();
        }
    }
}

/// The text a cell holds as it stands in the file; `None`: a formula, a number, a truth value.
pub(super) fn text_of(raw: &str) -> Option<&str> {
    if let Some(text) = raw.strip_prefix('\'') {
        return Some(text);
    }
    let other = raw.starts_with('=') || matches!(literal(raw), Value::Num(_) | Value::Bool(_));
    (!other).then_some(raw)
}

/// So many different texts are looked for again. What a list repeats – a country, the state of an
/// order – is among the first of them; behind these a text gets a number of its own each time,
/// which the format allows.
const KNOWN: usize = 1 << 20;

/// Gives the texts their numbers. The same texts in the same order get the same ones: the sheets
/// are written with one of these, the texts themselves with another.
#[derive(Default)]
pub(super) struct Numbers<'a> {
    known: HashMap<&'a str, u32>,
    /// How many different ones there are.
    pub(super) different: u32,
    /// How many cells asked.
    pub(super) cells: u64,
}

impl<'a> Numbers<'a> {
    /// The number of `text`, and whether it is the first with it.
    pub(super) fn of(&mut self, text: &'a str) -> (u32, bool) {
        self.cells += 1;
        if let Some(number) = self.known.get(text) {
            return (*number, false);
        }
        let number = self.different;
        self.different += 1;
        if self.known.len() < KNOWN {
            self.known.insert(text, number);
        }
        (number, true)
    }
}

/// Writes the part: the texts of all cells of `wb`, as `numbers` counted them.
pub(super) fn write(out: &mut Package, wb: &Workbook, numbers: &Numbers) -> Result<(), String> {
    out.part(PART)?;
    let (cells, different) = (numbers.cells, numbers.different);
    out.text(&format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{cells}" uniqueCount="{different}">"#
    ))?;
    let mut again = Numbers::default();
    for raw in wb.sheets.iter().flat_map(|sh| sh.cells.values()) {
        let Some(text) = text_of(raw).filter(|text| again.of(*text).1) else {
            continue;
        };
        // (Excel drops blanks at the edges without the attribute)
        let edges = text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace);
        out.text(match edges || text.contains(['\n', '\t']) {
            true => r#"<si><t xml:space="preserve">"#,
            false => "<si><t>",
        })?;
        out.text(&esc(text))?;
        out.text("</t></si>")?;
    }
    out.text("</sst>")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(wb: &Workbook) -> Texts {
        let mut numbers = Numbers::default();
        for raw in wb.sheets.iter().flat_map(|sh| sh.cells.values()) {
            text_of(raw).map(|text| numbers.of(text));
        }
        let mut out = Package::new();
        write(&mut out, wb, &numbers).unwrap();
        Texts::read(&out.finish().unwrap()).unwrap()
    }

    #[test]
    fn a_text_stands_there_once_as_it_is() {
        let mut wb = Workbook::new();
        let row = ["b", " two ", "b", "'007", "7", "=\"x\"", "TRUE", "b"];
        for (c, raw) in row.into_iter().enumerate() {
            wb.sheets[0].set(0, c as u32, raw);
        }
        wb.sheets[0].set(1, 0, "a & <b>\n");
        let texts = there_and_back(&wb);
        let all: Vec<_> = (0..5).filter_map(|n| texts.get(n)).collect();
        assert_eq!(all, ["b", " two ", "007", "a & <b>\n"]);
    }

    /// (behind those that are looked for again: the numbers of cells and texts still agree)
    #[test]
    fn a_text_that_is_not_known_gets_a_number_of_its_own() {
        let mut numbers = Numbers::default();
        let words: Vec<String> = (0..KNOWN + 2).map(|n| n.to_string()).collect();
        for (n, word) in words.iter().enumerate() {
            assert_eq!(numbers.of(word), (n as u32, true));
        }
        assert_eq!(numbers.of("0"), (0, false));
        let last = KNOWN as u32 + 2;
        assert_eq!(numbers.of(&words[KNOWN + 1]), (last, true));
        assert_eq!(
            (numbers.different, numbers.cells),
            (last + 1, u64::from(last) + 2)
        );
    }
}
