//! What an app prints: its name, its pages and how to get it as a PDF.

use std::io;
use std::sync::Arc;
use ultar_office::pdf::PdfDoc;

/// Gives the document as a PDF; runs on a thread of the dialog.
pub type Make = Arc<dyn Fn() -> io::Result<Vec<u8>> + Send + Sync>;

/// An open document whose pages are printed as pictures.
pub trait Pages {
    /// The size of each page in points.
    fn sizes(&self) -> Vec<(f32, f32)>;

    /// The page `i` (from 0) at `dpi`: its size in pixels and its lines, 3 bytes for each pixel or
    /// 1 (gray); `None`: it cannot be drawn.
    fn draw(&mut self, i: usize, dpi: u32, color: bool) -> Option<(u32, u32, Vec<u8>)>;
}

impl Pages for PdfDoc {
    fn sizes(&self) -> Vec<(f32, f32)> {
        (0..self.pages()).map(|i| self.page_size(i)).collect()
    }

    fn draw(&mut self, i: usize, dpi: u32, color: bool) -> Option<(u32, u32, Vec<u8>)> {
        self.render_print(i, dpi, color)
    }
}

/// Opens the document for its pictures; runs on a thread of the dialog.
pub type Open = Arc<dyn Fn() -> io::Result<Box<dyn Pages>> + Send + Sync>;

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
    /// How its pages become pictures when it came from elsewhere: an app that reads such documents
    /// in a process apart draws them there. `None`: this app made it, and it is drawn here.
    pub open: Option<Open>,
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
            open: None,
        }
    }
}
