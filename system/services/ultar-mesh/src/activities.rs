//! What the apps say is open in them, and which app is in front: what "continue on another
//! device" hands over.
//!
//! An app says it once, when it changes. While the mesh is off this service ends when nobody
//! needs it (`docs/archiv/architecture/dienste-bei-bedarf.md`); what was said before is kept in a file
//! of its own (mode 0600) in a folder that ends with the system, so that it can be handed over
//! when the person switches the mesh on later.

use crate::node::Node;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::launcher_id;
use ultar_bus::messages::mesh::Activity;
#[cfg(doc)]
use ultar_bus::messages::mesh::SetActivity;
use ultar_svckit::store;

/// Apps whose reports of what is open are kept.
pub const MAX_REPORTED: usize = 16;
/// Reports kept of one app: one per window, or per file a program from another system opened.
pub const MAX_OF_APP: usize = 8;

/// What one window of an app said is open in it.
#[derive(Serialize, Deserialize, Clone)]
struct Report {
    /// The window (`None`: the program does not know it, [`SetActivity::window`]).
    window: Option<u32>,
    activity: Activity,
}

/// What was said.
#[derive(Serialize, Deserialize, Default)]
struct Said {
    /// Whose apps said it.
    person: Option<String>,
    front: Option<Activity>,
    /// By app, the newest last.
    reported: BTreeMap<String, Vec<Report>>,
}

impl Said {
    /// Takes what `window` of the app `name` says now, in place of what it said before. A
    /// program that does not know its windows said it of a file: only the same file's goes.
    fn take(&mut self, name: &str, window: Option<u32>, activity: Option<Activity>) {
        let room = self.reported.len() < MAX_REPORTED;
        let title = activity.as_ref().map(|a| a.title.clone());
        let old = |r: &Report| {
            let same_file = title.as_ref().is_none_or(|t| r.activity.title == *t);
            r.window == window && (window.is_some() || same_file)
        };
        if let Some(all) = self.reported.get_mut(name) {
            all.retain(|r| !old(r));
        }
        if let Some(activity) = activity.filter(|_| room || self.reported.contains_key(name)) {
            let all = self.reported.entry(name.to_owned()).or_default();
            all.push(Report { window, activity });
            if all.len() > MAX_OF_APP {
                all.remove(0);
            }
        }
        self.reported.retain(|_, all| !all.is_empty());
    }

    /// What the app `name` said about its window with the title `title`: the newest report the
    /// title names, else the newest of a window that says itself what it shows (a browser's
    /// window has the same title for every page).
    fn about(&self, name: &str, title: &str) -> Option<&Activity> {
        let newest_first = || self.reported.get(name).into_iter().flatten().rev();
        let named = |r: &&Report| {
            let shown = r.activity.title.as_str();
            !shown.is_empty() && title.contains(shown)
        };
        let report = newest_first().find(named);
        let report = report.or_else(|| newest_first().find(|r| r.window.is_some()));
        report.map(|r| &r.activity)
    }
}

/// What was said, and where the next run of the service finds it.
#[derive(Default)]
pub(crate) struct Activities {
    said: Said,
    file: Option<PathBuf>,
}

impl Activities {
    /// `user` is in front; `true` when somebody else was: what their apps said is forgotten.
    pub(crate) fn whose(&mut self, user: Option<&str>) -> bool {
        if self.said.person.as_deref() == user {
            return false;
        }
        self.said = Said {
            person: user.map(str::to_owned),
            ..Said::default()
        };
        true
    }
}

/// The activity under the id the launcher knows the app by (surfaces say
/// `org.ultar.files`, the launcher and an app's bus name say `files`).
fn known_to_launcher(mut activity: Activity) -> Activity {
    activity.app = launcher_id(&activity.app).to_owned();
    activity
}

impl Node {
    /// Goes on with what the last run of the service left in `file`. The file is taken away: a
    /// run that crashes leaves nothing old behind.
    pub fn activities_in(&mut self, file: &Path) {
        self.activities.said = store::load(file).unwrap_or_default();
        let _ = std::fs::remove_file(file);
        self.activities.file = Some(file.to_path_buf());
    }

    /// Leaves it for the next run.
    pub fn keep_activities(&self) {
        if let Some(file) = &self.activities.file {
            let _ = store::save(file, &self.activities.said);
        }
    }

    /// An app reports the activity in front (`None`: nothing to hand over).
    pub fn set_activity(&mut self, activity: Option<Activity>) {
        self.activities.said.front = activity.filter(|a| !a.app.is_empty());
    }

    /// What would be handed over now.
    pub fn in_front(&self) -> Option<&Activity> {
        self.activities.said.front.as_ref()
    }

    /// The app with the bus name `name` says what is open in its window `window`
    /// ([`SetActivity::window`]; `None` as the activity: nothing). It is kept under the app's id
    /// until that window says otherwise, and is in front as long as nobody names another app.
    /// `false`: the app tried to speak for another one.
    pub fn report(&mut self, name: &str, window: Option<u32>, activity: Option<Activity>) -> bool {
        let activity = activity.map(known_to_launcher);
        if activity.as_ref().is_some_and(|a| a.app != name) {
            return false;
        }
        let said = &mut self.activities.said;
        said.take(name, window, activity.clone());
        let in_front = said.front.as_ref().is_none_or(|a| a.app == name);
        if in_front {
            // a window that shows nothing any more: another one of the app may still
            said.front = activity.or_else(|| said.about(name, "").cloned());
        }
        true
    }

    /// The shell names the app in front and the title of its window. What the app itself said
    /// about that window counts (it knows the place or the file); without a report, the app is
    /// offered as it is.
    pub fn set_front(&mut self, front: Option<Activity>) {
        let front = front.map(known_to_launcher).filter(|a| !a.app.is_empty());
        let said = &mut self.activities.said;
        let reported = front.as_ref().and_then(|a| said.about(&a.app, &a.title));
        said.front = reported.cloned().or(front);
    }
}
