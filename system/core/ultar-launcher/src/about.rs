//! What a person knows an installed app by (`launcher.about`): its name, whether its program is
//! part of the system, and how much of its room is the person's own data.
//!
//! The Store lists every installed app, also one its catalogue does not name. For those it had
//! the bare id (`backup`), and for an app of the system image a size that was only the note its
//! package unpacks (seen on G1 on 26.12.2026: "42 B" beside each of them).

use crate::appid::AppId;
use crate::launcher::{lock, Core, Launcher};
use crate::profile::ProfileName;
use crate::size::Taken;
use crate::store::Entry;
use std::time::Instant;
use ultar_bus::messages::launcher::{AboutReply, AppAbout, MAX_ABOUT};

/// The app `id` as a person who reads `lang` knows it; its data is not looked at.
fn known(core: &Core, id: &AppId, entry: &Entry, lang: &str) -> AppAbout {
    let manifest = core.manifest(id).ok();
    // an app from another system names a program of its own area, never one of this image
    let of_ours = entry.profile != ProfileName::Foreign;
    let in_system = manifest
        .as_ref()
        .is_some_and(|m| of_ours && crate::programs::in_package(&m.ui.exec).is_none());
    let names = manifest.map(|m| m.names).unwrap_or_default();
    AppAbout {
        app: id.to_string(),
        name: names.named(lang, id.as_str()).name,
        in_system,
        data_bytes: None,
    }
}

impl Launcher {
    /// The installed apps and language packs by name, in the language `lang` (empty: the one of
    /// the launcher's own questions).
    pub fn about(&self, lang: &str) -> AboutReply {
        let now = Instant::now();
        let core = lock(&self.core);
        let lang = if lang.is_empty() {
            core.look.lang()
        } else {
            lang
        };
        let mut pending = core.pending_sizes();
        let installed = core.store.state.apps().filter(|(_, e)| e.installed);
        let mut apps: Vec<AppAbout> = installed
            .take(MAX_ABOUT)
            .enumerate()
            .map(|(index, (id, entry))| AppAbout {
                data_bytes: data(core.size(id, index, now, &mut pending)),
                ..known(&core, id, entry, lang)
            })
            .collect();
        let room = MAX_ABOUT - apps.len();
        let packs = Self::locale_list(&core.config).into_iter().take(room);
        let packs: Vec<AppAbout> = packs
            .filter_map(|pack| crate::locale::named(&core.config, &pack.app))
            .map(|pack| AppAbout {
                app: pack.id,
                name: pack.name,
                in_system: false,
                data_bytes: None,
            })
            .collect();
        drop(core);
        self.fill_sizes(pending, now, |index, taken| {
            if let Some(app) = apps.get_mut(index) {
                app.data_bytes = data(taken);
            }
        });
        apps.extend(packs);
        AboutReply { apps }
    }
}

/// The data of what was measured.
fn data(taken: Option<Taken>) -> Option<u64> {
    taken.map(|t| t.data)
}
