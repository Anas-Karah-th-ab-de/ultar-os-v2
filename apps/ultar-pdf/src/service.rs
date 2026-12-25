//! The app's side of the device mesh: it reports which document is open on which page, so
//! the person can continue it on another device (`ultar_pick::Continued`, OFFEN-PLAN 6.4) – with
//! the document's file or, when notes, a signature or fields are not saved yet, a draft.
//! The bus policy allows every app exactly `mesh.set_activity`; nothing else is touched.
//!
//! The app id towards the bus and the compositor.

use crate::app::App;
use crate::doc::DocState;
use std::time::Duration;
use ultar_bus::Client;
use ultar_pick::{Continued, Showing};

/// App id towards compositor and bus (the launcher knows it as `pdf`).
pub const APP_ID: &str = "org.ultar.pdf";

impl App {
    /// The document and the page shown (`files://<area>/<file>#page=N`). One that was handed over
    /// open has no address here: only the page is named. `None`: nothing is open.
    pub fn place(&self) -> Option<String> {
        let page = || format!("files:///#page={}", self.view.page + 1);
        let open = self.doc.state == DocState::Open;
        self.activity_uri().or_else(|| open.then(page))
    }

    /// Names the file the document came from, also while its changes are shown from memory.
    fn came_from(&self) -> Option<String> {
        let origin = || self.edit.origin.as_ref()?.key();
        self.doc.shared_key().or_else(origin)
    }

    /// The document with the changes so far, as a save would write it: it goes to another device
    /// as a draft when the person continues there before saving here.
    pub fn draft(&self) -> Option<(String, Vec<u8>)> {
        let bytes = self.edit.bytes.as_ref()?;
        Some((self.title_name()?, bytes.to_vec()))
    }

    /// Tells the device mesh what is shown, when that changed; `now` is any clock that runs on.
    pub fn tell(&self, bus: &Client, shared: &mut Continued, now: Duration) {
        let (place, file) = (self.place(), self.came_from());
        let title = self.title_name().unwrap_or_default();
        let shows = Showing {
            title: &title,
            place: place.as_deref(),
            file: file.as_deref().filter(|_| place.is_some()),
            unsaved: self.edit.dirty().then_some(self.edit.steps.now),
        };
        let open = || self.doc.shared_file();
        shared.tell(bus, now, shows, open, || self.draft());
    }
}

#[cfg(test)]
mod tests {
    use ultar_bus::messages::mesh::SetActivity;
    use ultar_bus::{Call, Message};

    #[test]
    fn the_contract_is_the_mesh_service() {
        // SetActivity is a versioned call to `mesh.set_activity`.
        assert_eq!(
            (
                <SetActivity as Call>::SERVICE,
                <SetActivity as Call>::METHOD
            ),
            ("mesh", "set_activity")
        );
        assert_eq!(<SetActivity as Message>::VERSION, 2);
    }
}
