//! The Store for the helper (OFFEN-PLAN 5.5a): `store_show` opens the Store at an app's page or
//! at its updates – through the Store's own deep link (`store://app/<id>`, `store://updates`,
//! `apps/ultar-store/src/deeplink.rs`), the way the shell's "Details in Store" does. Installing,
//! updating and removing stay with the person in the Store (its own buttons and the
//! administrator's confirmation); the helper reaches no catalogue and installs nothing.

use crate::toolbox::{done, BusTools, BAD, CALL_TIME};
use crate::tools::{Call, Outcome};
use ultar_bus::messages::launcher::{Role, Start};

/// The tool of this file.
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

impl BusTools<'_> {
    /// `store_show`.
    pub(crate) fn run_store(&self, tool: &str, call: &Call) -> Option<Outcome> {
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
