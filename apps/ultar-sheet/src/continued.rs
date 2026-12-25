//! "Continue on another device" (OFFEN-PLAN 6.4): what the app tells the device mesh about the
//! open workbook (`ultar_pick::Continued`) – its name, the sheet and the cell the person is at,
//! and the saved file or, with unsaved changes, a draft of them.

use crate::app::SheetApp;
use crate::{file, place};
use std::path::Path;
use std::time::Duration;
use ultar_bus::Client;
use ultar_pick::{Continued, Showing};

/// Where the person is: the open workbook, sheet and cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// `files://` URI of the workbook, with sheet and cell as fragment. A workbook that was
    /// handed over open has no address here: `files:///` and the place.
    pub uri: String,
    /// Sheet name.
    pub sheet: String,
    /// Cell, like `B7`.
    pub cell: String,
}

impl SheetApp {
    /// Where the person is.
    pub fn report(&self) -> Report {
        let book = &self.core.book;
        let sheet = book.sheet().name.clone();
        let (row, col) = self.core.sel.active;
        let path = book.path.as_deref();
        let base = path.and_then(|p| place::uri_of(p, &self.areas));
        let base = base.unwrap_or_else(|| "files:///".to_owned());
        Report {
            uri: place::with_spot(&base, &sheet, row, col),
            sheet,
            cell: ultar_office::sheet::cell_name(row, col),
        }
    }

    /// What a save would write now, and under which name: it goes to another device as a draft
    /// when the person continues there before saving here.
    pub fn draft(&self) -> Option<(String, Vec<u8>)> {
        let (name, book) = (self.suggested_name(), &self.core.book);
        let format = self.format_for(Path::new(&name));
        let (bytes, _) = file::write_bytes(&book.wb, format, book.active).ok()?;
        Some((name, bytes))
    }

    /// Tells the device mesh what is shown, when that changed; `now` is any clock that runs on.
    pub fn tell(&self, bus: &Client, shared: &mut Continued, now: Duration) {
        let (book, place) = (&self.core.book, self.report().uri);
        let name = book.name().unwrap_or_else(|| self.suggested_name());
        let file = book.shared_key();
        let shows = Showing {
            title: &name,
            place: Some(&place),
            file: file.as_deref(),
            unsaved: book.dirty().then_some(book.version),
        };
        let open = || book.shared_file();
        shared.tell(bus, now, shows, open, || self.draft());
    }
}
