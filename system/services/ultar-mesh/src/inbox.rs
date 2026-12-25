//! The folder for received files (`mesh.inbox`, `mesh.set_inbox`; Settings › Mesh,
//! docs/archiv/ui/mesh.md §2.1): one of the person's folders as a `files://` place, the downloads
//! until the person chooses one. The mesh reaches no folder itself – it hands the place to
//! the launcher with each file it receives (`launcher.file_receive`, [`crate::file_gate`]),
//! and the launcher opens it one name at a time and falls back to the downloads when it is
//! not there. Kept across restarts in the service's state (`inbox-place`).

use crate::service::{serve, MeshService};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ultar_bus::messages::mesh::Done;
use ultar_bus::messages::mesh_received::{inbox_ok, Inbox, InboxPlace, SetInbox};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_svckit::Bus;

/// The name of the state file below the service's state folder.
pub const FILE: &str = "inbox-place";

/// The chosen folder, shared by the service (which sets it) and the launcher's gate (which
/// names it with each received file).
#[derive(Debug, Default)]
pub struct ChosenFolder {
    file: Option<PathBuf>,
    place: Mutex<String>,
}

impl ChosenFolder {
    /// The folder kept in `file` (the downloads when there is none or it is not a folder
    /// of the person's areas).
    pub fn load(file: &Path) -> Self {
        let kept: String = ultar_svckit::store::load(file).unwrap_or_default();
        let place = if inbox_ok(&kept) { kept } else { String::new() };
        Self {
            file: Some(file.to_owned()),
            place: Mutex::new(place),
        }
    }

    /// The folder now (empty: the downloads).
    pub fn place(&self) -> String {
        self.place.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Takes `place` when it is a folder of the person's areas (or empty) and keeps it;
    /// `false`, changing nothing, otherwise or when it cannot be kept.
    pub fn set(&self, place: &str) -> bool {
        if !inbox_ok(place) {
            return false;
        }
        let kept = self
            .file
            .as_deref()
            .is_none_or(|file| ultar_svckit::store::save(file, &place.to_owned()).is_ok());
        if kept {
            if let Ok(mut now) = self.place.lock() {
                place.clone_into(&mut now);
            }
        }
        kept
    }
}

impl MeshService {
    /// Answers `mesh.inbox` and `mesh.set_inbox` (and passes `mesh.peer_list`, `peer_fetch` to
    /// [`crate::browse_service`]); every other request is given back. The
    /// folder is the launcher's matter: a mesh that keeps received files in a folder of its
    /// own (without `--files launcher`) offers neither call (`UnknownMethod`), so Settings
    /// shows no choice that would change nothing.
    pub(crate) fn inbox_call(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        let method = request.method().to_owned();
        if method != Inbox::METHOD && method != SetInbox::METHOD {
            // a paired device as a place in Files (`crate::browse_service`)
            return self.browse_call(request, bus);
        }
        if !self.launcher.files {
            let _ = request.fail(ErrorCode::UnknownMethod);
        } else if method == Inbox::METHOD {
            let place = self.received_into.place();
            serve::<Inbox>(request, |_, _| InboxPlace { place });
        } else {
            let inbox = &self.received_into;
            serve::<SetInbox>(request, |c, _| Done {
                ok: inbox.set(&c.place),
            });
        }
        None
    }
}
