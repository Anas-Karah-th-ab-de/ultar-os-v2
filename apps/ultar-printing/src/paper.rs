//! What an app prints: its name, its pages and how to get it as a PDF.

use std::io;
use std::sync::Arc;

/// Gives the document as a PDF; runs on a thread of the dialog.
pub type Make = Arc<dyn Fn() -> io::Result<Vec<u8>> + Send + Sync>;

/// What is printed.
#[derive(Clone)]
pub struct Paper {
    /// The document's name, as the question of the system names it.
    pub name: String,
    /// Its pages; `None`: they are not known before it is laid out (the dialog lays it out
    /// when it opens and keeps the result while it is open).
    pub pages: Option<u32>,
    /// The page the window shows, counted from 1 ("This page").
    pub current: Option<u32>,
    /// The password the document was opened with: such a document leaves as pictures of its
    /// pages wherever the printer takes them, never as the file.
    pub password: Option<String>,
    /// The document as a PDF.
    pub pdf: Make,
}

impl Paper {
    /// A document that becomes a PDF only for printing (a text, a table, a picture).
    pub fn made(name: &str, pdf: Make) -> Paper {
        Paper {
            name: name.to_owned(),
            pages: None,
            current: None,
            password: None,
            pdf,
        }
    }
}
