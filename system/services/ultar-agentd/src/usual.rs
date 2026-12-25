//! "Your usual" (OFFEN-PLAN 5.3b, H10): the apps a person has open and where their windows
//! stand, kept under a name ("work"), and opened there again when they ask for that name. Kept
//! are app ids the launcher named when the person said so, and the place of each app's window as
//! a part of the screen (`shell.places`; on the phone there is none) – no window title, no
//! document – in one file of the person's own folder. Nothing starts by itself: opening needs
//! the person's request, and after data from outside their yes in the system dialog as for every
//! change.

use crate::flows::id_of;
use crate::toolbox::{done, BusTools, BAD, CALL_TIME};
use crate::tools::{Call, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::{AppStatus, List, Role, Start};
use ultar_bus::messages::shell_places::{AppPlace, Arrange, Places};

/// Most names kept.
pub const MAX_KEPT: usize = 20;
/// Most apps under one name.
pub const MAX_APPS: usize = 20;
/// Longest name, in bytes.
const MAX_NAME: usize = 80;
/// Largest file that is read.
const MAX_FILE: u64 = 64 * 1024;

/// One set of apps.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Usual {
    /// The name as the person said it.
    pub name: String,
    /// The apps, in the order they are opened: the one in front last.
    pub apps: Vec<String>,
    /// Where the window of each app stood; an app without one opens as usual.
    #[serde(default)]
    pub places: Vec<AppPlace>,
}

/// The sets of one person, by the [`id_of`] their name.
#[derive(Clone, Debug)]
pub struct Shelf {
    file: PathBuf,
}

impl Shelf {
    /// The sets kept in `dir`.
    pub fn open(dir: &Path) -> Self {
        Self {
            file: dir.join("usual.json"),
        }
    }

    /// Every set; none when there is no file or it cannot be read.
    pub fn all(&self) -> BTreeMap<String, Usual> {
        let small = std::fs::metadata(&self.file).is_ok_and(|m| m.len() <= MAX_FILE);
        let text = small.then(|| std::fs::read_to_string(&self.file).ok());
        let kept = text.flatten().and_then(|t| serde_json::from_str(&t).ok());
        let mut kept: BTreeMap<String, Usual> = kept.unwrap_or_default();
        let ok = |u: &Usual| u.apps.len() <= MAX_APPS && u.apps.iter().all(|a| app_ok(a));
        kept.retain(|_, usual| ok(usual));
        for usual in kept.values_mut() {
            let apps = &usual.apps;
            usual.places.retain(|p| p.is_valid() && apps.contains(&p.app));
            usual.places.truncate(MAX_APPS);
        }
        kept
    }

    fn write(&self, kept: &BTreeMap<String, Usual>) -> bool {
        let Ok(text) = serde_json::to_string_pretty(kept) else {
            return false;
        };
        let part = self.file.with_extension("part");
        let dir = self.file.parent().is_some_and(|d| d.is_dir());
        dir && std::fs::write(&part, text).is_ok() && std::fs::rename(&part, &self.file).is_ok()
    }

    /// Keeps `apps` with the `places` of their windows under `name` (in the place of what had
    /// that name).
    pub fn keep(
        &self,
        name: &str,
        apps: Vec<String>,
        places: Vec<AppPlace>,
    ) -> Result<(), &'static str> {
        let (name, id) = (name.trim(), id_of(name));
        if id.is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("it needs a name");
        }
        if apps.is_empty() {
            return Err("no app is open");
        }
        let mut kept = self.all();
        if !kept.contains_key(&id) && kept.len() >= MAX_KEPT {
            return Err("too many are kept already; delete one first");
        }
        let usual = Usual {
            name: name.to_owned(),
            apps,
            places,
        };
        kept.insert(id, usual);
        self.write(&kept)
            .then_some(())
            .ok_or("it could not be written")
    }

    /// Forgets the set called `name`; whether there was one.
    pub fn delete(&self, name: &str) -> bool {
        let mut kept = self.all();
        kept.remove(&id_of(name)).is_some() && self.write(&kept)
    }
}

/// An app id as the launcher names them (the file is the helper's own, but it is not trusted
/// more than needed).
fn app_ok(app: &str) -> bool {
    ultar_catalog::model::valid_catalog_id(app)
}

/// The apps of `list` that have a window open (a service in the background is none).
pub fn open_now(list: &[AppStatus]) -> Vec<String> {
    let window = |app: &&AppStatus| {
        let mut runs = app.instances.iter();
        runs.any(|i| i.role == Role::Ui && i.state.is_active())
    };
    let ids = list.iter().filter(window).map(|a| a.app.clone());
    ids.filter(|a| app_ok(a)).take(MAX_APPS).collect()
}

/// The place of each of `apps` among the `windows` of the screen (bottom to top): the window in
/// front counts. The apps come out in the order of those windows, so that what is opened last
/// is in front again.
fn placed(apps: Vec<String>, windows: Vec<AppPlace>) -> (Vec<String>, Vec<AppPlace>) {
    let mut places: Vec<AppPlace> = Vec::new();
    for window in windows.into_iter().filter(|w| w.is_valid()) {
        if apps.contains(&window.app) {
            places.retain(|place| place.app != window.app);
            places.push(window);
        }
    }
    let depth = |app: &String| places.iter().position(|place| place.app == *app);
    let mut apps = apps;
    apps.sort_by_key(depth);
    (apps, places)
}

impl BusTools<'_> {
    fn usual_save(&self, shelf: &Shelf, name: &str) -> Outcome {
        let Ok(list) = self.client.call(&List {}, CALL_TIME) else {
            return done(false, "the app list is not reachable");
        };
        // (no such service on the phone: every window fills the screen there)
        let windows = self.client.call(&Places {}, CALL_TIME);
        let windows = windows.map(|reply| reply.windows).unwrap_or_default();
        let (apps, places) = placed(open_now(&list.apps), windows);
        let told = match places.is_empty() {
            true => format!("kept: {}", apps.join(", ")),
            false => format!("kept with the places of the windows: {}", apps.join(", ")),
        };
        match shelf.keep(name, apps, places) {
            Ok(()) => done(true, &told),
            Err(why) => done(false, why),
        }
    }

    fn start_usual(&self, shelf: &Shelf, name: &str) -> Outcome {
        let kept = shelf.all();
        let Some(usual) = kept.get(&id_of(name)) else {
            let names: Vec<&str> = kept.values().map(|u| u.name.as_str()).collect();
            return match names.is_empty() {
                true => done(false, "nothing is kept yet; usual_save keeps what is open"),
                false => done(false, &format!("kept are: {}", names.join(", "))),
            };
        };
        if !usual.places.is_empty() {
            // before the apps: each window then opens where it stood
            let windows = usual.places.clone();
            let _ = self.client.call(&Arrange { windows }, CALL_TIME);
        }
        let mut away = Vec::new();
        for app in &usual.apps {
            if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
                return done(false, "stopped");
            }
            let start = Start {
                app: app.clone(),
                role: Role::Ui,
                activation_token: None,
                uri: None,
                new_window: false,
            };
            if self.client.call(&start, CALL_TIME).is_err() {
                away.push(app.as_str());
            }
        }
        if away.is_empty() {
            return done(true, &format!("opened: {}", usual.apps.join(", ")));
        }
        let some = away.len() < usual.apps.len();
        done(some, &format!("did not open: {}", away.join(", ")))
    }

    /// The tools of this file; `None` for every other tool.
    pub(crate) fn run_usual(&self, tool: &str, call: &Call) -> Option<Outcome> {
        if !["usual_save", "start_usual", "usual_delete"].contains(&tool) {
            return None;
        }
        let Some(shelf) = self.flows.as_ref().map(crate::flows::Store::usual) else {
            return Some(done(false, "nothing is kept on this device"));
        };
        let name = call.arg("name");
        Some(match tool {
            "usual_save" => self.usual_save(&shelf, name),
            "start_usual" => self.start_usual(&shelf, name),
            _ if name.trim().is_empty() => done(false, BAD),
            _ => done(shelf.delete(name), ""),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::launcher::{InstanceState, InstanceStatus};
    use ultar_bus::messages::shell_places::Spot;

    fn app(id: &str, role: Role, state: InstanceState) -> AppStatus {
        AppStatus {
            app: id.into(),
            uid: 20001,
            profile: "app".into(),
            version: "1".into(),
            instances: vec![InstanceStatus {
                role,
                state,
                pid: 1,
                restarts: 0,
                last_exit: None,
            }],
            size_bytes: None,
        }
    }

    fn window(app: &str, spot: Spot) -> AppPlace {
        AppPlace {
            app: app.into(),
            spot,
            display: 0,
            workspace: 0,
        }
    }

    #[test]
    fn the_window_in_front_is_the_place_of_its_app_and_opens_last() {
        let windows = vec![
            window("editor", Spot::Full),
            window("files", Spot::Left), // physical
            window("editor", Spot::Right), // physical
            window("else", Spot::Full),
        ];
        let open = ["editor", "pdf", "files"].map(str::to_owned).to_vec();
        let (apps, places) = placed(open, windows.clone());
        assert_eq!(apps, ["pdf", "files", "editor"], "an app without a window first");
        assert_eq!(places, windows[1..3]);
    }

    #[test]
    fn only_apps_with_an_open_window_are_kept() {
        let list = [
            app("files", Role::Ui, InstanceState::Running),
            app("store", Role::Service, InstanceState::Running),
            app("pdf", Role::Ui, InstanceState::Stopped),
            app("editor", Role::Ui, InstanceState::Running),
        ];
        assert_eq!(open_now(&list), ["files", "editor"]);
    }

    #[test]
    fn a_set_is_kept_replaced_forgotten_and_a_spoiled_file_starts_nothing() {
        let dir = std::env::temp_dir().join(format!("usual-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shelf = Shelf::open(&dir);
        let apps = |ids: &[&str]| ids.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        let keep = |name: &str, ids: &[&str]| shelf.keep(name, apps(ids), Vec::new());
        keep(" العمل ", &["files"]).unwrap();
        let place = window("editor", Spot::Full);
        let places = vec![place.clone()];
        shelf.keep("العمل", apps(&["files", "editor"]), places).unwrap();
        let kept = shelf.all();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[&id_of("العمل")].apps, ["files", "editor"]);
        assert_eq!(kept[&id_of("العمل")].places, [place]);
        assert!(keep("", &["files"]).is_err());
        assert!(keep("x", &[]).is_err(), "nothing open");
        for n in 1..MAX_KEPT {
            keep(&format!("n{n}"), &["files"]).unwrap();
        }
        assert!(keep("one more", &["files"]).is_err());
        assert!(shelf.delete("العمل") && !shelf.delete("العمل"));
        // an id that is none is not started, whatever the file says
        let spoiled = r#"{"x":{"name":"x","apps":["../../bin/sh"]}}"#;
        std::fs::write(dir.join("usual.json"), spoiled).unwrap();
        assert!(shelf.all().is_empty());
        // a file from before the places, and one with places that are none
        let old = r#"{"x":{"name":"x","apps":["files"]},"y":{"name":"y","apps":["pdf"],"places":
            [{"app":"pdf","spot":"Full","display":99,"workspace":0},
             {"app":"editor","spot":"Full","display":0,"workspace":0}]}}"#;
        std::fs::write(dir.join("usual.json"), old).unwrap();
        let kept = shelf.all();
        assert_eq!(kept.len(), 2);
        assert!(kept.values().all(|usual| usual.places.is_empty()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
