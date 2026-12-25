//! "Your usual" (OFFEN-PLAN 5.3b, H10): the apps a person has open, kept under a name ("work"),
//! and opened again when they ask for that name. Kept are only app ids the launcher named when
//! the person said so – no window title, no document, no place on the screen – in one file of
//! the person's own folder. Nothing starts by itself: opening needs the person's request, and
//! after data from outside their yes in the system dialog as for every change.

use crate::flows::id_of;
use crate::toolbox::{done, BusTools, BAD, CALL_TIME};
use crate::tools::{Call, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::{AppStatus, List, Role, Start};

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
    /// The apps, in the launcher's order.
    pub apps: Vec<String>,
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

    /// Keeps `apps` under `name` (in the place of what had that name).
    pub fn keep(&self, name: &str, apps: Vec<String>) -> Result<(), &'static str> {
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

impl BusTools<'_> {
    fn usual_save(&self, shelf: &Shelf, name: &str) -> Outcome {
        let Ok(list) = self.client.call(&List {}, CALL_TIME) else {
            return done(false, "the app list is not reachable");
        };
        let apps = open_now(&list.apps);
        let told = format!("kept: {}", apps.join(", "));
        match shelf.keep(name, apps) {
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
        shelf.keep(" العمل ", apps(&["files"])).unwrap();
        shelf.keep("العمل", apps(&["files", "editor"])).unwrap();
        let kept = shelf.all();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[&id_of("العمل")].apps, ["files", "editor"]);
        assert!(shelf.keep("", apps(&["files"])).is_err());
        assert!(shelf.keep("x", Vec::new()).is_err(), "nothing open");
        for n in 1..MAX_KEPT {
            shelf.keep(&format!("n{n}"), apps(&["files"])).unwrap();
        }
        assert!(shelf.keep("one more", apps(&["files"])).is_err());
        assert!(shelf.delete("العمل") && !shelf.delete("العمل"));
        // an id that is none is not started, whatever the file says
        let spoiled = r#"{"x":{"name":"x","apps":["../../bin/sh"]}}"#;
        std::fs::write(dir.join("usual.json"), spoiled).unwrap();
        assert!(shelf.all().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
