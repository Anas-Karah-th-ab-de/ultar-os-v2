//! The Store for the helper (OFFEN-PLAN 5.5a): `store_search` asks the Store's background
//! service which apps of the signed catalogue fit some words; `store_show` opens the Store at an app's page or
//! at its updates – through the Store's own deep link (`store://app/<id>`, `store://updates`,
//! `apps/ultar-store/src/deeplink.rs`), the way the shell's "Details in Store" does. Installing,
//! updating and removing stay with the person in the Store (its own buttons and the
//! administrator's confirmation); the helper reads no catalogue itself and installs nothing.

use crate::toolbox::{done, BusTools, BAD, CALL_TIME};
use crate::tools::{Call, Outcome};
use ultar_bus::messages::launcher::{List, Role, Start};
use ultar_bus::messages::store::{
    words_ok, Search, SearchReply, ERROR_NO_CATALOG, ERROR_WORDS,
};
use ultar_bus::{BusError, ErrorCode};

/// The tool that looks in the catalogue.
pub const STORE_SEARCH: &str = "store_search";
/// The tool that opens the Store.
pub const STORE_SHOW: &str = "store_show";
/// The Store's id at the launcher.
const STORE: &str = "store";
/// What `app` names for the updates page.
const UPDATES: &str = "updates";

/// The Store's deep link for `app` (an app id of the catalogue, or `updates`); `None`: no such
/// id (the catalogue's own rule, `ultar_catalog::model::valid_catalog_id`).
pub fn link(app: &str) -> Option<String> {
    let app = app.trim();
    if app.eq_ignore_ascii_case(UPDATES) {
        return Some("store://updates".to_owned());
    }
    let app = ultar_bus::messages::launcher::launcher_id(app);
    ultar_catalog::model::valid_catalog_id(app).then(|| format!("store://app/{app}"))
}

/// The found apps in lines for the model; `installed`: the ids the launcher knows (`None`: it
/// did not answer).
fn listed(reply: &SearchReply, installed: Option<&[String]>) -> String {
    let lines = reply.apps.iter().map(|app| {
        let state = match installed {
            Some(ids) if ids.contains(&app.id) => "installed",
            Some(_) => "not installed",
            None => "",
        };
        format!(
            "{} | {} | {} | by {} | {state}",
            app.id, app.name, app.summary, app.publisher
        )
    });
    lines.collect::<Vec<_>>().join("\n")
}

impl BusTools<'_> {
    /// `store_search`.
    fn store_search(&self, words: &str) -> Outcome {
        if !words_ok(words) {
            return done(false, BAD);
        }
        let ask = Search {
            words: words.to_owned(),
        };
        match self.client.call(&ask, CALL_TIME) {
            Ok(reply) if reply.apps.is_empty() => done(true, "no app of the catalogue fits"),
            Ok(reply) => {
                let list = self.client.call(&List {}, CALL_TIME).ok();
                let ids: Option<Vec<String>> =
                    list.map(|l| l.apps.into_iter().map(|a| a.app).collect());
                done(true, &listed(&reply, ids.as_deref()))
            }
            Err(BusError::Remote(ErrorCode::Service(ERROR_NO_CATALOG))) => {
                done(false, "the Store has not loaded its catalogue yet")
            }
            Err(BusError::Remote(ErrorCode::Service(ERROR_WORDS))) => done(false, BAD),
            Err(_) => done(false, "the Store's service does not answer"),
        }
    }

    /// The tools of this file; `None` for every other tool.
    pub(crate) fn run_store(&self, tool: &str, call: &Call) -> Option<Outcome> {
        if tool == STORE_SEARCH {
            return Some(self.store_search(call.arg("words")));
        }
        if tool != STORE_SHOW {
            return None;
        }
        let Some(uri) = link(call.arg("app")) else {
            return Some(done(false, BAD));
        };
        let start = Start {
            app: STORE.to_owned(),
            role: Role::Ui,
            activation_token: None,
            uri: Some(uri),
            new_window: false,
        };
        Some(match self.client.call(&start, CALL_TIME) {
            Ok(_) => done(
                true,
                "the Store shows it; installing or removing is the person's step there",
            ),
            Err(_) => done(false, "the Store could not be opened"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_apps_say_whether_they_are_installed() {
        let app = |id: &str| ultar_bus::messages::store::Found {
            id: id.into(),
            name: "Table".into(),
            summary: "Workbooks".into(),
            publisher: "KM".into(),
        };
        let reply = SearchReply {
            apps: vec![app("sheet"), app("other")],
        };
        let known = listed(&reply, Some(&["sheet".to_owned()]));
        assert_eq!(
            known,
            "sheet | Table | Workbooks | by KM | installed\nother | Table | Workbooks | by KM | not installed"
        );
        assert!(!listed(&reply, None).contains("installed"));
        let tool = crate::tools::find(STORE_SEARCH).unwrap();
        assert_eq!(tool.risk, crate::tools::Risk::Reads);
    }

    #[test]
    fn only_an_app_id_or_the_updates_become_a_store_link() {
        assert_eq!(link("media").as_deref(), Some("store://app/media"));
        assert_eq!(
            link(" km-code-craft.appbuilder ").as_deref(),
            Some("store://app/km-code-craft.appbuilder")
        );
        assert_eq!(
            link("org.ultar.files").as_deref(),
            Some("store://app/files")
        );
        assert_eq!(link("Updates").as_deref(), Some("store://updates"));
        for bad in [
            "",
            "../x",
            "a/b",
            "x?action=remove",
            "app id",
            ".hidden",
            "a..b",
        ] {
            assert_eq!(link(bad), None, "{bad}");
        }
        let tool = crate::tools::find(STORE_SHOW).unwrap();
        assert_eq!(tool.args, ["app"]);
        assert_eq!(tool.risk, crate::tools::Risk::Changes);
    }
}
