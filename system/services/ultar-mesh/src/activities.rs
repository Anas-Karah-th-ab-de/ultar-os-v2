//! What the apps say is open in them, and which app is in front: what "continue on another
//! device" hands over.
//!
//! An app says it once, when it changes. While the mesh is off this service ends when nobody
//! needs it (`docs/architecture/dienste-bei-bedarf.md`); what was said before is kept in a file
//! of its own (mode 0600) in a folder that ends with the system, so that it can be handed over
//! when the person switches the mesh on later.

use crate::node::Node;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::launcher_id;
use ultar_bus::messages::mesh::Activity;
use ultar_svckit::store;

/// Apps whose report of what is open is kept.
pub const MAX_REPORTED: usize = 16;

/// What was said.
#[derive(Serialize, Deserialize, Default)]
struct Said {
    /// Whose apps said it.
    person: Option<String>,
    front: Option<Activity>,
    reported: BTreeMap<String, Activity>,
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

    /// The app with the bus name `name` says what is open in it (`None`: nothing). It is
    /// kept under the app's id until the app says otherwise, and is in front as long as
    /// nobody names another app. `false`: the app tried to speak for another one.
    pub fn report(&mut self, name: &str, activity: Option<Activity>) -> bool {
        let activity = activity.map(known_to_launcher);
        if activity.as_ref().is_some_and(|a| a.app != name) {
            return false;
        }
        let said = &mut self.activities.said;
        said.reported.remove(name);
        if let Some(a) = activity
            .as_ref()
            .filter(|_| said.reported.len() < MAX_REPORTED)
        {
            said.reported.insert(name.to_owned(), a.clone());
        }
        let in_front = said.front.as_ref().is_none_or(|a| a.app == name);
        if in_front {
            said.front = activity;
        }
        true
    }

    /// The shell names the app in front. What that app itself reported counts (it knows
    /// the place or the file); without a report, the app is offered as it is.
    pub fn set_front(&mut self, front: Option<Activity>) {
        let front = front.map(known_to_launcher).filter(|a| !a.app.is_empty());
        let said = &mut self.activities.said;
        let reported = front.as_ref().and_then(|a| said.reported.get(&a.app));
        said.front = reported.cloned().or(front);
    }
}
