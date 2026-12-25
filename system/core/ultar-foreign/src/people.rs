//! Whose answers the apps from other systems have (`docs/archiv/architecture/adr-personen.md`,
//! OFFEN-PLAN 1.6): the apps are installed for the device, with the network and the folders an
//! administrator allowed them there, but the camera, the microphone and whatever else an Android
//! app asks for is each person's own word. The apps carry the answers of the person who was in
//! front last; those of the others wait beside them. What was answered before people were told
//! apart belongs to the first person in front.

use crate::service::ForeignService;
use crate::state::{AppRecord, State};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ultar_bus::messages::session::SessionState;
use ultar_bus::RawEvent;
use ultar_svckit::person::removed;
use ultar_svckit::Bus;

/// What one person answered about one Android app.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// Allowed from now on.
    #[serde(default)]
    granted: Vec<String>,
    /// Refused.
    #[serde(default)]
    denied: Vec<String>,
}

/// The answers beside those the apps carry.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct People {
    /// Whose answers the apps carry (`None`: people were not told apart yet).
    #[serde(default)]
    whose: Option<String>,
    /// Account name → app → answers.
    #[serde(default)]
    others: BTreeMap<String, BTreeMap<String, Answers>>,
}

impl AppRecord {
    fn answers(&self) -> Answers {
        Answers {
            granted: self.apk.android.granted.clone(),
            denied: self.apk.android.denied.clone(),
        }
    }

    /// Takes `answers`, never for more than the app declares (it may have been updated).
    fn answer(&mut self, answers: Answers) {
        let android = &mut self.apk.android;
        (android.granted, android.denied) = (answers.granted, answers.denied);
        let declared = &android.declared;
        android.granted.retain(|word| declared.contains(word));
        android.denied.retain(|word| declared.contains(word));
    }
}

impl State {
    /// `user` came in front: from now on the apps have their answers; `false`: they had them
    /// already. An app nobody asked them about has none.
    pub fn person(&mut self, user: &str) -> bool {
        if self.people.whose.as_deref() == Some(user) {
            return false;
        }
        let Some(before) = self.people.whose.replace(user.to_owned()) else {
            return true;
        };
        let given = |app: &AppRecord| (app.id.clone(), app.answers());
        let theirs = self.apps.iter().map(given);
        let theirs = theirs.filter(|(_, answers)| *answers != Answers::default());
        self.people.others.insert(before, theirs.collect());
        let mut own = self.people.others.remove(user).unwrap_or_default();
        for app in &mut self.apps {
            app.answer(own.remove(&app.id).unwrap_or_default());
        }
        true
    }

    /// The accounts `names` were removed: their answers go; `false`: there were none.
    pub fn forget_people(&mut self, names: &[String]) -> bool {
        let others = &mut self.people.others;
        let before = others.len();
        others.retain(|name, _| !names.contains(name));
        if self
            .people
            .whose
            .as_ref()
            .is_some_and(|w| names.contains(w))
        {
            // they were in front last: whoever comes next starts without answers
            for app in &mut self.apps {
                app.answer(Answers::default());
            }
            self.people.whose = Some(String::new());
            return true;
        }
        self.people.others.len() != before
    }

    /// The app `id` was removed: an app that gets its id later has nobody's answers.
    pub fn forget(&mut self, id: &str) {
        self.apps.retain(|app| app.id != id);
        for answers in self.people.others.values_mut() {
            answers.remove(id);
        }
    }
}

impl ForeignService {
    /// `session.state`: with somebody else in front "this time only" is over, and the apps have
    /// the answers of the person who came.
    pub(crate) fn follow_person(&mut self, event: &RawEvent, bus: &Bus<'_, Self>) {
        if let Some(names) = removed(event) {
            if self.state.forget_people(&names) {
                self.save(bus);
            }
            return;
        }
        let Ok(state) = event.decode::<SessionState>() else {
            return;
        };
        if !self.front.follow(state) {
            return;
        }
        self.once.clear();
        self.notes.clear();
        let user = self.front.user().map(str::to_owned);
        if user.is_some_and(|user| self.state.person(&user)) {
            self.save(bus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, declared: &[&str]) -> AppRecord {
        let text = format!(
            "id = \"{id}\"\nname = \"{id}\"\nnames = []\nsource = \"apk\"\npackage = \"p\"\n\
             entry = \"e\"\nversion = \"1\"\nicon = \"\"\nexec = \"x\"\nargs = []\n\
             network = false\nlan = false\nfolders = []\n"
        );
        let mut app: AppRecord = toml::from_str(&text).unwrap();
        app.apk.android.declared = declared.iter().map(|w| (*w).to_owned()).collect();
        app
    }

    fn may(state: &State, id: &str) -> (bool, bool) {
        let app = state.get(id).unwrap();
        (app.may_film(false), app.may_record())
    }

    #[test]
    fn everybody_answers_for_themselves() {
        let mut state = State::default();
        let mut scan = app("foreign.apk-scan", &["camera", "microphone"]);
        scan.apk.android.set("camera", true);
        state.put(scan);
        // answered before people were told apart: the first one's
        assert!(state.person("anna") && !state.person("anna"));
        assert_eq!(may(&state, "foreign.apk-scan"), (true, false));
        assert!(state.person("bert"));
        assert_eq!(
            may(&state, "foreign.apk-scan"),
            (false, false),
            "never asked"
        );
        let mut scan = state.get("foreign.apk-scan").cloned().unwrap();
        scan.apk.android.set("microphone", true);
        scan.apk.android.set("camera", false);
        state.put(scan);
        assert!(state.person("anna"));
        assert_eq!(may(&state, "foreign.apk-scan"), (true, false), "hers");
        // kept across a restart of the service
        let kept = toml::to_string(&state).unwrap();
        let mut state: State = toml::from_str(&kept).unwrap();
        assert!(state.person("bert"));
        assert_eq!(may(&state, "foreign.apk-scan"), (false, true), "his");
    }

    #[test]
    fn the_answers_of_a_removed_account_go() {
        let mut state = State::default();
        let mut scan = app("foreign.apk-scan", &["camera"]);
        scan.apk.android.set("camera", true);
        state.put(scan);
        state.person("anna");
        state.person("bert");
        assert!(!state.forget_people(&["clara".into()]));
        assert!(state.forget_people(&["anna".into()]));
        assert!(state.people.others.is_empty());
        // the one who was in front last: the next person does not get what he answered
        let mut scan = state.get("foreign.apk-scan").cloned().unwrap();
        scan.apk.android.set("camera", true);
        state.put(scan);
        assert!(state.forget_people(&["bert".into()]));
        assert_eq!(may(&state, "foreign.apk-scan"), (false, false));
        assert!(state.person("clara"));
        assert_eq!(may(&state, "foreign.apk-scan"), (false, false));
        assert!(!state.forget_people(&["bert".into()]), "nothing is left");
    }

    #[test]
    fn a_new_app_under_an_old_id_and_an_update_get_no_more_than_was_said() {
        let mut state = State::default();
        let mut scan = app("foreign.apk-scan", &["camera", "microphone"]);
        scan.apk.android.set("camera", true);
        scan.apk.android.set("microphone", true);
        state.put(scan);
        state.person("anna");
        state.person("bert");
        // an update that declares less: her old answer counts only for what is declared
        state.put(app("foreign.apk-scan", &["microphone"]));
        state.person("anna");
        let words = |state: &State| state.get("foreign.apk-scan").unwrap().answers().granted;
        assert_eq!(words(&state), ["microphone"]);
        // removed with him in front, another app under that id: she is asked anew
        state.person("bert");
        state.forget("foreign.apk-scan");
        state.put(app("foreign.apk-scan", &["camera", "microphone"]));
        state.person("anna");
        assert_eq!(may(&state, "foreign.apk-scan"), (false, false));
    }
}
