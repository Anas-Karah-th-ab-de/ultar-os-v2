//! Keeping the search history (`search.history`): writing an opened result down and running
//! a remembered entry again (also the start surface's "Recent"). Split out of `sheets.rs` so each stays a small module.

use super::bar::{launch, SETTINGS};
use super::sheets::open_app;
use super::{Effect, Opening, Outcome, Shell};
use crate::model::history::Record;
use crate::model::search::panel_area;
use ultar_bus::messages::launcher::launcher_id;
use ultar_surface::proto::ShellWindow;

/// The Files app: its window is also the system's choice of a file for another app, so only a
/// click on it says that the person opened it.
const FILES: &str = "org.ultar.files";

/// Writes one opened result into the search history (when `search.history` is on; a file only
/// with `privacy.file_history`) and asks for it to be kept beside the shell.
pub(super) fn remember(s: &mut Shell, record: Record) -> Option<Effect> {
    let sources = &s.d.overview.sources;
    let wanted = sources.opened_files || !matches!(record, Record::File(..));
    if sources.history && wanted {
        s.d.overview.history.record(record);
        Some(Effect::History)
    } else {
        None
    }
}

/// Apps that show their first window go into "Recent" however they were opened: with a file, by
/// the helper, from a terminal – a click on the shell is only one way. One that opens by itself at
/// the sign-in (`apps.autostart`) was opened by nobody.
pub(super) fn windows_opened(s: &mut Shell, windows: &[ShellWindow]) -> Option<Effect> {
    let opened = crate::model::apps::opened_apps(&s.d.windows, windows, &s.d.catalog);
    let mut kept = None;
    for app in opened.into_iter().filter(|app| app != FILES) {
        let waiting = &mut s.d.overview.autostart;
        let itself = (waiting.iter()).position(|a| launcher_id(a) == launcher_id(&app));
        if let Some(itself) = itself {
            waiting.remove(itself);
            continue;
        }
        let record = Record::App(app);
        // a click wrote it down already
        if s.d.overview.history.entries.first() != Some(&record) {
            kept = remember(s, record).or(kept);
        }
    }
    kept
}

/// A remembered entry runs again: a search returns to the field, an app or a panel opens
/// (and is remembered again, newest first).
pub(super) fn open_record(s: &mut Shell, record: &Record) -> Outcome {
    match record {
        Record::Search(t) => {
            s.d.overview.query = t.clone();
            Outcome::surfaces()
        }
        Record::App(id) => {
            let mut out = open_app(s, id);
            out.effects.extend(remember(s, Record::App(id.clone())));
            out
        }
        Record::Setting(panel) => {
            let area = panel_area(panel);
            let mut out = launch(s, SETTINGS, Opening::settings_page(area));
            out.effects
                .extend(remember(s, Record::Setting(panel.clone())));
            out
        }
        Record::File(uri, name) => {
            s.d.open = crate::model::Open::None;
            let mut out = Outcome::effect_and_close(Effect::OpenFile {
                uri: uri.clone(),
                name: name.clone(),
            });
            out.effects
                .extend(remember(s, Record::File(uri.clone(), name.clone())));
            out
        }
    }
}
