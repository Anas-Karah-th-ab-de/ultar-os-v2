//! What saving a workbook through the model loses. The model has cells with their content and a
//! plain format, widths, heights, frozen panes and the direction; everything else of an Excel
//! file is gone after the next save. This module names those things, so the app can warn before
//! it writes over the file (and keep the original beside it), as `docx::lossy_features` does.

use super::package::{archive, open};
use super::strings::PART;
use super::{attr, local, read_zip_entry, sheet_list};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::io::{BufRead, Cursor};

/// Every key [`lossy_features`] can name, in the order it names them.
pub const FEATURES: [&str; 22] = [
    "charts",
    "pictures",
    "comments",
    "macros",
    "pivot_tables",
    "tables",
    "objects",
    "other_files",
    "merged_cells",
    "conditional",
    "validation",
    "links",
    "filter",
    "protection",
    "hidden",
    "outline",
    "array_formulas",
    "names",
    "rich_text",
    "borders",
    "fonts",
    "print_setup",
];

/// The feature a part of the package stands for.
fn of_part(name: &str) -> Option<&'static str> {
    let rest = name.strip_prefix("xl/")?;
    let folder = rest.split('/').next().unwrap_or(rest);
    Some(match folder {
        "charts" | "chartsheets" | "diagrams" => "charts",
        "media" | "drawings" => "pictures",
        "threadedComments" => "comments",
        "pivotTables" | "pivotCache" | "slicers" | "timelines" => "pivot_tables",
        "tables" => "tables",
        "embeddings" | "activeX" | "ctrlProps" => "objects",
        "externalLinks" | "queryTables" => "other_files",
        _ if folder.starts_with("comments") => "comments",
        _ if folder.starts_with("vbaProject") => "macros",
        _ => return None,
    })
}

/// The feature an element outside the cells stands for.
fn of_element(e: &quick_xml::events::BytesStart) -> Option<&'static str> {
    Some(match local(e.name().as_ref()) {
        b"mergeCell" => "merged_cells",
        b"conditionalFormatting" => "conditional",
        b"dataValidation" => "validation",
        b"hyperlink" => "links",
        b"autoFilter" => "filter",
        // (LibreOffice writes the element in every file, mostly without any protection)
        b"sheetProtection" if on(e, b"sheet") => "protection",
        b"workbookProtection" if on(e, b"lockStructure") => "protection",
        b"definedName" => "names",
        b"brk" => "print_setup",
        b"sheet" if attr(e, b"state").is_some_and(|s| s != "visible") => "hidden",
        b"col" if on(e, b"hidden") => "hidden",
        b"col" if attr(e, b"outlineLevel").is_some_and(|l| l != "0") => "outline",
        _ => return None,
    })
}

fn on(e: &quick_xml::events::BytesStart, key: &[u8]) -> bool {
    matches!(attr(e, key).as_deref(), Some("1") | Some("true"))
}

/// Calls `see` with every element of `xml` that starts.
fn elements(xml: impl BufRead, see: &mut dyn FnMut(&quick_xml::events::BytesStart)) {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => see(e),
            // (a sheet is looked at in two halves: the first ends inside it)
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

/// A sheet split into what stands before its cells, the cells, and what follows them.
fn halves(xml: &str) -> (&str, &str, &str) {
    let from = xml.find("<sheetData").unwrap_or(xml.len());
    let to = xml.rfind("</sheetData>").unwrap_or(from).max(from);
    (&xml[..from], &xml[from..to], &xml[to..])
}

/// What one sheet holds beyond the model. The cells can be hundreds of megabytes: they are only
/// searched for the few words that matter, not taken apart a second time.
fn of_sheet(xml: &[u8], add: &mut dyn FnMut(&'static str)) {
    let text = String::from_utf8_lossy(xml);
    let (head, cells, tail) = halves(&text);
    for part in [head, tail.strip_prefix("</sheetData>").unwrap_or(tail)] {
        elements(part.as_bytes(), &mut |e| {
            if let Some(key) = of_element(e) {
                add(key);
            }
        });
    }
    let levels = cells.match_indices(" outlineLevel=\"");
    if levels
        .into_iter()
        .any(|(at, word)| !cells[at + word.len()..].starts_with('0'))
    {
        add("outline");
    }
    for (word, key) in [
        (" hidden=\"1\"", "hidden"),
        (" hidden=\"true\"", "hidden"),
        (" t=\"array\"", "array_formulas"),
        (" t=\"dataTable\"", "array_formulas"),
    ] {
        if cells.contains(word) {
            add(key);
        }
    }
}

/// Borders, and more than one font (or an underlined one), in the styles the cells use.
fn of_styles(xml: &[u8], add: &mut dyn FnMut(&'static str)) {
    let (mut part, mut looks) = (Vec::new(), std::collections::BTreeSet::new());
    let mut look = String::new();
    elements(xml, &mut |e| {
        let name = local(e.name().as_ref()).to_vec();
        match name.as_slice() {
            b"fonts" | b"borders" | b"fills" | b"cellStyleXfs" | b"cellXfs" | b"dxfs" => {
                part = name;
            }
            b"font" if part == b"fonts" => {
                looks.insert(std::mem::take(&mut look));
            }
            b"name" | b"sz" if part == b"fonts" => {
                look.push_str(&attr(e, b"val").unwrap_or_default());
                look.push(' ');
            }
            b"u" | b"strike" | b"vertAlign" if part == b"fonts" => {
                let value = attr(e, b"val").unwrap_or_default();
                if !matches!(value.as_str(), "none" | "false" | "0" | "baseline") {
                    add("fonts");
                }
            }
            b"left" | b"right" | b"top" | b"bottom" | b"diagonal"
                if part == b"borders" && attr(e, b"style").is_some_and(|s| s != "none") =>
            {
                add("borders");
            }
            _ => {}
        }
    });
    looks.insert(look);
    // (the first font begins with nothing gathered yet)
    looks.remove("");
    if looks.len() > 1 {
        add("fonts");
    }
}

/// The features of an `.xlsx` that saving through the model would lose, as the stable keys of
/// [`FEATURES`]. Empty for a file the model carries completely (as far as this looks: the paper
/// and the margins of a print-out are not looked at).
pub fn lossy_features(bytes: &[u8]) -> Vec<&'static str> {
    let mut found = std::collections::BTreeSet::new();
    let mut add = |key: &'static str| {
        found.insert(key);
    };
    if let Ok(z) = zip::ZipArchive::new(Cursor::new(bytes)) {
        // (a name that is no valid text names no feature)
        for name in z.file_names().flatten() {
            if let Some(key) = of_part(&name) {
                add(key);
            }
        }
    }
    let read = |name: &str| read_zip_entry(bytes, name).unwrap_or_default();
    elements(&read("xl/workbook.xml")[..], &mut |e| {
        if let Some(key) = of_element(e) {
            add(key);
        }
    });
    for (_, path) in sheet_list(bytes).unwrap_or_default() {
        of_sheet(&read(&path), &mut add);
    }
    of_styles(&read("xl/styles.xml"), &mut add);
    let mut file = archive(bytes);
    let texts = file.as_mut().map(|file| open(file, PART));
    if let Ok(Ok(Some(texts))) = texts {
        elements(texts, &mut |e| {
            if local(e.name().as_ref()) == b"rPr" {
                add("rich_text");
            }
        });
    }
    FEATURES.into_iter().filter(|k| found.contains(k)).collect()
}
