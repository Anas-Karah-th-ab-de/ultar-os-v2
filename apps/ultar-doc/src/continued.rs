//! "Continue on another device" (OFFEN-PLAN 6.4): what the app tells the device mesh about the
//! open document (`ultar_pick::Continued`) – its name, the block the caret is in, and the saved
//! file or, with unsaved changes, a draft of them. Without the mesh nothing happens.

use crate::app::App;
use crate::place;
use crate::state::Doc;
use std::time::Duration;
use ultar_bus::Client;
use ultar_pick::{Continued, Showing};
use ultar_ui::ui::UiError;
use ultar_ui::Size;

impl Doc {
    /// Puts the caret at the start of block `block` (the last one when there are fewer).
    pub fn go_to_block(&mut self, block: usize) {
        self.cursor.block = block.min(self.document.blocks.len().saturating_sub(1));
        self.clamp();
    }
}

impl App {
    /// The document and the block the caret is in (`files://<area>/<file>#b<block>`). A document
    /// that was handed over open has no address here: only the place is named.
    pub fn place(&self) -> String {
        let path = self.doc.path.as_deref();
        let file = path.and_then(|p| place::uri_of(p, &self.areas));
        let file = file.unwrap_or_else(|| "files:///".to_owned());
        format!("{file}#b{}", self.doc.cursor.block)
    }

    /// Builds the window anew when it no longer has the size `seen`. Its first real size also
    /// brings the block into sight that the address named (the document came from another device);
    /// a lower one (the keyboard on the screen took its room) keeps the caret in sight.
    pub fn sized(&mut self, seen: &mut Size) -> Result<(), UiError> {
        let now = self.ui.size();
        let before = std::mem::replace(seen, now);
        if before == now {
            return Ok(());
        }
        let typing = before.h > now.h && self.caret_seen(before.h - now.h);
        self.rebuild()?;
        if typing || before == Size::new(0.0, 0.0) {
            self.show_caret()?;
        }
        Ok(())
    }

    /// What a save would write now, and under which name: it goes to another device as a draft
    /// when the person continues there before saving here.
    pub fn draft(&self) -> Option<(String, Vec<u8>)> {
        Some((self.suggested("docx"), self.doc.docx_bytes().ok()?))
    }

    /// Tells the device mesh what is shown, when that changed; `now` is any clock that runs on.
    pub fn tell(&self, bus: &Client, shared: &mut Continued, now: Duration) {
        let (doc, place) = (&self.doc, self.place());
        let new = || self.suggested("docx");
        let (name, file) = (doc.name().unwrap_or_else(new), doc.shared_key());
        let shows = Showing {
            title: &name,
            place: Some(&place),
            file: file.as_deref(),
            unsaved: doc.dirty().then(|| doc.revision()),
        };
        let open = || doc.shared_file();
        shared.tell(bus, now, shows, open, || self.draft());
    }
}
