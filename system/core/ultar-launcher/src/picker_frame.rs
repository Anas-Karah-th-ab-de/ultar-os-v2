//! Tells the compositor which Files window is the choice of a file for which app (OFFEN-PLAN
//! 9.2b): one line per ticket in [`PICKERS_FILE`] beside the compositor's rights file
//! (`ultar-compositor`, `app_pickers.rs`). The compositor gives the window that names the
//! ticket the security frame and holds the asking app's windows back behind it. Files learns
//! the asking app's id from the request's address, which only the launcher completes.

use crate::launcher::{lock, Launcher};
use crate::open::Opening;
use crate::rightsfile::bus_identity;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::filepick::{split_asker, split_places, split_request, with_asker};
use ultar_bus::messages::launcher::{FileShown, Role};
use ultar_bus::ErrorCode;

/// Name of the pickers file, beside the compositor's rights file.
pub const PICKERS_FILE: &str = "app-pickers.toml";
/// Most pickers announced at once (the oldest goes first).
const MAX_PICKERS: usize = 16;
const HEADER: &str =
    "# Written by ultar-launcher: file choices on the screen (ticket, Files, asking app). Do not edit.\n";

/// One announced picker.
struct Shown {
    ticket: String,
    picker: u32,
    asker: u32,
}

/// The pickers announced to the compositor.
#[derive(Default)]
pub(crate) struct Frames(Mutex<Vec<Shown>>);

fn render(shown: &[Shown]) -> String {
    let mut text = HEADER.to_owned();
    for s in shown {
        text.push_str(&format!("{} = \"{} {}\"\n", s.ticket, s.picker, s.asker));
    }
    text
}

impl Launcher {
    /// The installed app with the bus identity `caller`: its id and uid.
    fn app_of(&self, caller: &str) -> Option<(String, u32)> {
        let core = lock(&self.core);
        let mut apps = core.store.state.apps().filter(|(_, e)| e.installed);
        apps.find(|(id, _)| bus_identity(id.as_str()) == caller)
            .map(|(id, e)| (id.to_string(), e.uid))
    }

    /// Whether the app `caller` may ask the person for a file (`launcher.pick`): its signed
    /// manifest declares the call and it has a window running – no app in the background puts
    /// a choice on the screen. The bus policy says besides which apps reach the call at all.
    /// An app from another system has no manifest of calls and no bus: it asks through the
    /// channel of its cell ([`crate::cellfiles`]) and needs the window like every other.
    pub(crate) fn may_pick(&self, caller: &str) -> bool {
        self.asks_from_window(caller, "launcher.pick").is_some()
    }

    /// The app `caller`, when its manifest declares the bus call `call` (an app from another
    /// system needs no such line) and it has a window running.
    pub(crate) fn asks_from_window(
        &self,
        caller: &str,
        call: &str,
    ) -> Option<crate::appid::AppId> {
        let (id, _) = self.app_of(caller)?;
        let id = crate::launcher::app_id(&id).ok()?;
        let core = lock(&self.core);
        let named = |m: crate::manifest::Manifest| crate::busnames::calls(&m.bus, call);
        let declared = crate::foreign::is_foreign_id(&id) || core.manifest(&id).is_ok_and(named);
        let window = (core.instances.iter())
            .any(|((app, role), i)| *app == id && *role == Role::Ui && i.state.is_active());
        drop(core);
        (declared && window).then_some(id)
    }

    /// `launcher.show_file` of the app `caller`: Files opens in the folder of its own file
    /// `place`, the file selected (`handover/show.rs`).
    pub(crate) fn show_file(
        self: &Arc<Self>,
        caller: &str,
        place: &str,
        files: &str,
    ) -> Result<FileShown, ErrorCode> {
        let Some(id) = self.asks_from_window(caller, "launcher.show_file") else {
            self.refused(caller);
            return Err(ErrorCode::PermissionDenied);
        };
        let declared = lock(&self.core).manifest(&id).map(|m| m.files);
        let areas = crate::areas::declared(&declared.unwrap_or_default());
        let uri = self.handover.show_address(place, &areas);
        let opening = Opening {
            token: None,
            uri: Some(uri.map_err(crate::handover::Refusal::code)?),
            new_window: true,
        };
        let started = self.start_opening(files, Role::Ui, &opening);
        let started = started.map_err(crate::service::code)?;
        Ok(FileShown {
            shown: started.opened,
        })
    }

    /// `uri` starts Files (`files`) for `caller`: a request to choose a file or folder is
    /// announced to the compositor and gets the asking app's id. Whatever id the caller wrote
    /// itself is dropped; any other address stays as it is.
    pub(crate) fn announce_picker(&self, caller: &str, files: &str, uri: &str) -> String {
        let (uri, _) = split_asker(split_places(uri).0);
        let (_, Some((_, ticket))) = split_request(uri) else {
            return uri.to_owned();
        };
        let asker = self.app_of(caller);
        if let Some((_, picker)) = self.app_of(&bus_identity(files)) {
            let shown = Shown {
                ticket: ticket.to_owned(),
                picker,
                asker: asker.as_ref().map_or(0, |(_, uid)| *uid),
            };
            let mut all = lock(&self.frames.0);
            all.retain(|s| s.ticket != ticket);
            if all.len() >= MAX_PICKERS {
                all.remove(0);
            }
            all.push(shown);
            self.write_pickers(&all);
        }
        match asker {
            Some((id, _)) => with_asker(uri, &id),
            None => uri.to_owned(),
        }
    }

    /// The choice with `ticket` is over: no window is a picker for it any more.
    pub(crate) fn picker_done(&self, ticket: &str) {
        let mut all = lock(&self.frames.0);
        let before = all.len();
        all.retain(|s| s.ticket != ticket);
        if all.len() != before {
            self.write_pickers(&all);
        }
    }

    /// No choice is shown any more: the person who was asked left.
    pub(crate) fn forget_pickers(&self) {
        let mut all = lock(&self.frames.0);
        if !std::mem::take(&mut *all).is_empty() {
            self.write_pickers(&all);
        }
    }

    /// Without the file the window simply has no frame; the choice itself does not need it.
    fn write_pickers(&self, all: &[Shown]) {
        let Some(rights) = &lock(&self.core).config.paths.compositor_rights else {
            return;
        };
        let path = rights.with_file_name(PICKERS_FILE);
        if crate::atomic::write(&path, render(all).as_bytes(), 0o644).is_err() {
            crate::rightsfile::withdraw(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_per_ticket() {
        let shown = [Shown {
            ticket: "ab01".into(),
            picker: 20001,
            asker: 20003,
        }];
        assert_eq!(render(&shown), format!("{HEADER}ab01 = \"20001 20003\"\n"));
        assert_eq!(render(&[]), HEADER);
    }
}
