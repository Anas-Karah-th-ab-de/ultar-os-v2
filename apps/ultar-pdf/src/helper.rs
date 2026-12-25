//! What the helper may do with a PDF (manifest `[agent]`, contract
//! `ultar_bus::messages::doc_actions`): find words, copy the text of pages, and find files by
//! their name. Nothing here writes, and a document with a password stays closed. Opening a document, also at a page, is
//! the launcher's (`files://…#page=N`, [`crate::place::page_of`]).

use crate::search::{find_in_text, tokens};
use crate::text::PageText;
use crate::worker::{load, Failure, Source};
use std::path::Path;
use ultar_bus::doc_service::Actions;
use ultar_bus::messages::doc_actions::{
    Request, Told, ERROR_ACTION, ERROR_LOCKED, ERROR_PLACE, ERROR_READ, MAX_TEXT, PDF,
};
use ultar_office::pdf::{OpenError, PdfDoc};

/// Most places of one search that are told.
const MAX_HITS: usize = 40;
/// Words shown on each side of a hit.
const AROUND: usize = 6;

/// The reader's side of the helper: it only looks.
pub const ACTIONS: Actions = Actions {
    app: PDF,
    look,
    change: None,
    find: Some(find),
    files: Some(files),
};

fn files(name: &str, areas: &Path) -> Result<Told, u32> {
    crate::names::find(name, areas, crate::names::LOOK_FOR)
}

fn find(words: &str, areas: &Path) -> Result<Told, u32> {
    let data = std::env::var_os("ULTAR_APP_DATA").filter(|v| !v.is_empty());
    let data = data.map_or_else(|| "/data".into(), std::path::PathBuf::from);
    crate::library::find(words, areas, &data, crate::library::READ_FOR)
}

fn open(path: &Path) -> Result<PdfDoc, u32> {
    let bytes = load(Source::Path(path.to_path_buf())).map_err(|e| match e {
        Failure::Read(_) => ERROR_PLACE,
        Failure::Pdf(_) => ERROR_READ,
    })?;
    // a damaged file must not end the service
    std::panic::catch_unwind(|| PdfDoc::open_kind(bytes))
        .map_err(|_| ERROR_READ)?
        .map_err(|e| match e {
            OpenError::Password => ERROR_LOCKED,
            _ => ERROR_READ,
        })
}

fn page_text(doc: &PdfDoc, page: usize) -> PageText {
    let read = std::panic::AssertUnwindSafe(|| PageText::new(&doc.page_lines(page)));
    std::panic::catch_unwind(read).unwrap_or_else(|_| PageText::from_words(Vec::new()))
}

fn look(request: &Request, path: &Path) -> Result<Told, u32> {
    match request.action.as_str() {
        "search" => Ok(search(&open(path)?, request.arg("words"))),
        "copy_text" => Ok(copy_text(&open(path)?, request.arg("page"))),
        _ => Err(ERROR_ACTION),
    }
}

/// The pages the words stand on, one line per hit with the words around it.
fn search(doc: &PdfDoc, words: &str) -> Told {
    let wanted = tokens(words);
    if wanted.is_empty() {
        return Told::no("name the words to look for");
    }
    let mut out = String::new();
    let (mut told, mut all) = (0, 0);
    for page in 0..doc.pages() {
        let text = page_text(doc, page);
        for hit in find_in_text(page, &text, &wanted) {
            all += 1;
            if told < MAX_HITS {
                told += 1;
                let first = hit.first.saturating_sub(AROUND);
                let last = (hit.last + AROUND).min(text.words.len() - 1);
                let around = text.text(first, last).replace('\n', " ");
                out.push_str(&format!("page {}: {around}\n", page + 1));
            }
        }
    }
    let pages = doc.pages();
    match all {
        0 => Told::done(&format!("not found in the {pages} pages")),
        _ if all > told => Told::done(&format!("{all} hits, the first {told}:\n{out}")),
        _ => Told::done(&format!("{all} hits:\n{out}")),
    }
}

/// The pages `span` names (from 0): `3`, `2-4`, or empty for all of them; `None`: no such pages.
fn span(span: &str, pages: usize) -> Option<(usize, usize)> {
    let span = ultar_i18n::numbers::to_western_digits(span.trim());
    if span.is_empty() {
        return (pages > 0).then(|| (0, pages - 1));
    }
    let (first, last) = span.split_once('-').unwrap_or((&span, &span));
    let first: usize = first.trim().parse().ok()?;
    let last: usize = last.trim().parse().ok()?;
    (first >= 1 && first <= last && last <= pages).then(|| (first - 1, last - 1))
}

fn copy_text(doc: &PdfDoc, wanted: &str) -> Told {
    let pages = doc.pages();
    let Some((first, last)) = span(wanted, pages) else {
        return Told::no(&format!("there is no such page; the document has {pages}"));
    };
    let mut out = String::new();
    for page in first..=last {
        out.push_str(&format!("page {} of {pages}:\n", page + 1));
        let text = page_text(doc, page).all();
        out.push_str(if text.trim().is_empty() {
            "(no text on this page; it may be a picture)"
        } else {
            &text
        });
        out.push('\n');
        if out.len() >= MAX_TEXT {
            break;
        }
    }
    Told::done(&out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_span_of_pages_is_read_and_checked() {
        assert_eq!(span("", 3), Some((0, 2)));
        assert_eq!(span("2", 3), Some((1, 1)));
        assert_eq!(span("٢-٣", 3), Some((1, 2)));
        for bad in ["0", "4", "3-2", "x", "1-9", "-1"] {
            assert_eq!(span(bad, 3), None, "{bad}");
        }
        assert_eq!(span("", 0), None);
    }

    /// The manifest names exactly the actions of the contract, and none to confirm.
    #[test]
    fn the_manifest_names_the_actions_of_the_contract() {
        use ultar_bus::messages::doc_actions::{Way, ACTIONS};
        let manifest = include_str!("../ultar-app.toml");
        let names = |change: bool| {
            let list: Vec<String> = ACTIONS
                .iter()
                .filter(|a| a.app == PDF && (a.way == Way::Change) == change)
                .map(|a| format!("\"{}\"", a.name))
                .collect();
            format!("= [{}]", list.join(", "))
        };
        assert!(manifest.contains(&format!("actions     {}", names(false))));
        assert!(manifest.contains(&format!("confirm     {}", names(true))));
    }
}
