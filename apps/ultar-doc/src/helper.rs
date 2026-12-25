//! What the helper may do with a text document (manifest `[agent]`, contract
//! `ultar_bus::messages::doc_actions`): read its text, add paragraphs at the end, replace
//! words. Each request opens the file for itself; a change – confirmed by the person before the
//! helper calls – is saved as the window saves (whole or not at all, the original kept beside
//! it when it holds parts the model does not keep), only into a `.docx`, and not over a file
//! another program wrote meanwhile.

use crate::state::{Doc, DocError};
use std::path::Path;
use ultar_bus::doc_service::Actions;
use ultar_bus::messages::doc_actions::{
    Request, Told, DOC, ERROR_ACTION, ERROR_BUSY, ERROR_PLACE, ERROR_READ, ERROR_SIZE, ERROR_WRITE,
};
use ultar_office::doc::{Block, Para, Style};

/// The word processor's side of the helper.
pub const ACTIONS: Actions = Actions {
    app: DOC,
    look,
    change: Some(change),
    find: None,
    files: None,
};

fn open(path: &Path) -> Result<Doc, u32> {
    Doc::open(path).map_err(|e| match e {
        DocError::TooBig => ERROR_SIZE,
        DocError::Damaged | DocError::Unsupported => ERROR_READ,
        _ => ERROR_PLACE,
    })
}

fn look(request: &Request, path: &Path) -> Result<Told, u32> {
    if request.action != "read_text" {
        return Err(ERROR_ACTION);
    }
    let text = open(path)?.document.to_text();
    Ok(Told::done(if text.trim().is_empty() {
        "the document is empty"
    } else {
        &text
    }))
}

fn change(request: &Request, path: &Path) -> Result<Told, u32> {
    let mut doc = open(path)?;
    if !doc.saves_in_place() {
        return Ok(Told::no("only a .docx document can be changed"));
    }
    let told = match request.action.as_str() {
        "insert_text" => insert(&mut doc, request.arg("text")),
        "replace" => replace(&mut doc, request.arg("find"), request.arg("with")),
        _ => return Err(ERROR_ACTION),
    };
    if told.ok {
        if doc.changed_outside() {
            return Err(ERROR_BUSY);
        }
        doc.save().map_err(|_| ERROR_WRITE)?;
    }
    Ok(told)
}

/// Every line of `text` becomes a paragraph at the end.
fn insert(doc: &mut Doc, text: &str) -> Told {
    if text.trim().is_empty() {
        return Told::no("there is no text to insert");
    }
    let mut added = 0;
    for line in text.trim_end().lines() {
        let para = Para::new(Style::Normal, line);
        doc.document.blocks.push(Block::Para(para));
        added += 1;
    }
    Told::done(&format!("{added} paragraphs added at the end"))
}

fn replace(doc: &mut Doc, find: &str, with: &str) -> Told {
    if find.is_empty() {
        return Told::no("name the words to replace");
    }
    match doc.replace_everywhere(find, with, true) {
        0 => Told::no("these words do not stand in the document; nothing was changed"),
        n => Told::done(&format!("{n} places replaced")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ask(action: &str, args: &[(&str, &str)]) -> Request {
        Request {
            action: action.to_owned(),
            place: String::new(),
            args: args
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    fn letter() -> PathBuf {
        let path = std::env::temp_dir().join(format!("doc-helper-{}.docx", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let text = "Dear Amal,\nthe price is 10.";
        let mut doc = Doc::from_document(ultar_office::doc::Document::from_text(text));
        doc.save_as(&path).unwrap();
        path
    }

    #[test]
    fn a_letter_is_read_extended_and_corrected_in_the_file() {
        let path = letter();
        let before = std::fs::read(&path).unwrap();
        let read = look(&ask("read_text", &[]), &path).unwrap();
        assert!(read.text.contains("the price is 10."), "{}", read.text);
        let none = [("find", "price of gold"), ("with", "x")];
        assert!(!change(&ask("replace", &none), &path).unwrap().ok);
        assert!(
            !change(&ask("insert_text", &[("text", " ")]), &path)
                .unwrap()
                .ok
        );
        assert_eq!(std::fs::read(&path).unwrap(), before, "nothing was written");
        let price = [("find", "10"), ("with", "12")];
        let told = change(&ask("replace", &price), &path).unwrap();
        assert_eq!(told, Told::done("1 places replaced"));
        let add = ask("insert_text", &[("text", "Regards\nSami")]);
        assert!(change(&add, &path).unwrap().ok);
        let now = look(&ask("read_text", &[]), &path).unwrap().text;
        assert!(
            now.contains("the price is 12.") && now.contains("Regards\nSami"),
            "{now}"
        );
        std::fs::remove_file(&path).unwrap();
        assert_eq!(look(&ask("read_text", &[]), &path), Err(ERROR_PLACE));
    }

    #[test]
    fn a_plain_text_file_is_read_and_never_changed() {
        let path = std::env::temp_dir().join(format!("doc-helper-{}.txt", std::process::id()));
        std::fs::write(&path, "one line").unwrap();
        assert!(look(&ask("read_text", &[]), &path).unwrap().ok);
        let add = ask("insert_text", &[("text", "more")]);
        assert!(!change(&add, &path).unwrap().ok);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one line");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_manifest_names_the_actions_of_the_contract() {
        use ultar_bus::messages::doc_actions::{Way, ACTIONS};
        let manifest = include_str!("../ultar-app.toml");
        let names = |change: bool| {
            let list: Vec<String> = ACTIONS
                .iter()
                .filter(|a| a.app == DOC && (a.way == Way::Change) == change)
                .map(|a| format!("\"{}\"", a.name))
                .collect();
            format!("= [{}]", list.join(", "))
        };
        assert!(manifest.contains(&format!("actions     {}", names(false))));
        assert!(manifest.contains(&format!("confirm     {}", names(true))));
    }
}
