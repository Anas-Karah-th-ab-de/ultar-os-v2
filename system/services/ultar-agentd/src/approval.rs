//! How the person confirms a step of the helper in the system dialog. The dialog shows the text
//! made from the exact action and answers with a grant for it: once, for a minute.
//!
//! Which question it is follows what the person would need to do the same themselves (the
//! coordinator's order after the run on the device of 24.12.2026; the owner may change it):
//!
//! * [`By::Person`] – "allow" or "deny" (`sysdialog.consent`): open an app, write into a
//!   document, send a message, close, delete, restart, look at the screen – and any change after
//!   the request read words of others (P6.7).
//! * [`By::Administrator`] – the password (`sysdialog.authenticate`): what an administrator
//!   decides. Building and installing software, the settings of the sensitive panels, and the
//!   lasting agreement that a flow starts by itself.

use crate::toolbox::{BusTools, APP_ID};
use crate::toolbox_system::SENSITIVE_PANELS;
use crate::tools::Toolbox;
use std::time::Duration;
use ultar_bus::messages::agent::Progress;
use ultar_bus::messages::sysdialog::{
    self, ActionSubject, AskConsent, AuthResult, Authenticate, Grant,
};
use ultar_bus::Text;

/// Whose matter an action is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// The person at the device allows or denies it.
    Person,
    /// An administrator's password confirms it.
    Administrator,
}

/// Tools that are an administrator's matter whatever their arguments.
pub const ADMINISTRATIVE: [&str; 2] = ["build_package", "install_package"];

/// Whose matter `action` is; `panel` names the panel of a setting (`None`: no such setting).
pub fn by(action: &ActionSubject, panel: impl FnOnce(&str) -> Option<String>) -> By {
    let tool = action.tool.as_str();
    let administrative = match tool {
        "setting_set" => {
            let key = action.args.iter().find(|(name, _)| name == "key");
            let key = key.map_or("", |(_, value)| value);
            panel(key).is_none_or(|panel| SENSITIVE_PANELS.contains(&panel.as_str()))
        }
        _ => ADMINISTRATIVE.contains(&tool),
    };
    if administrative {
        By::Administrator
    } else {
        By::Person
    }
}

/// A confirmation the person gave, not yet used.
pub(crate) struct Approval {
    grant: Option<Grant>,
    asked_ms: u64,
}

impl Approval {
    /// Spends the grant for `action`, the action exactly as it runs now: `false` when the
    /// grant is for another action, used already, older than its question or than a minute.
    pub(crate) fn spend(self, action: &ActionSubject) -> bool {
        let now = crate::grant::now_ms();
        crate::grant::ledger()
            .spend(self.grant.as_ref(), action, self.asked_ms, now)
            .is_ok()
    }
}

impl BusTools<'_> {
    /// The person agrees to `tool` without arguments and the grant is spent at once; without
    /// that nothing happens.
    pub(crate) fn confirmed(&self, tool: &str) -> bool {
        let action = ActionSubject::new(tool, &[]);
        self.confirmed_for(&action, None)
            .is_some_and(|approval| approval.spend(&action))
    }

    /// Asks the person to confirm `action` in the system dialog, the way [`by`] says; `why`
    /// tells what the action alone does not. `None`: not confirmed. The grant is spent right
    /// before the action runs ([`Approval::spend`]), with the action as it is then.
    pub(crate) fn confirmed_for(
        &self,
        action: &ActionSubject,
        why: Option<Text>,
    ) -> Option<Approval> {
        let panel = |key: &str| self.item(key).map(|(panel, _)| panel);
        match by(action, panel) {
            By::Administrator => self.confirmed_by_administrator(action),
            By::Person => {
                let ask = AskConsent {
                    app_id: APP_ID.to_owned(),
                    app_name: "helper".to_owned(),
                    subject: action.clone(),
                    why,
                };
                self.asked(action, &ask)
            }
        }
    }

    /// Asks for an administrator's password, whatever the action.
    pub(crate) fn confirmed_by_administrator(&self, action: &ActionSubject) -> Option<Approval> {
        let ask = Authenticate {
            app_id: APP_ID.to_owned(),
            app_name: "helper".to_owned(),
            action: action.text(),
            subject: Some(action.clone()),
        };
        self.asked(action, &ask)
    }

    fn asked<Q>(&self, action: &ActionSubject, ask: &Q) -> Option<Approval>
    where
        Q: ultar_bus::Call<Reply = sysdialog::AuthenticateReply>,
    {
        // whoever watches sees that this step waits for the person
        self.note(&Progress::Waiting(action.tool.clone()));
        let asked_ms = crate::grant::now_ms();
        let wait = Duration::from_millis(sysdialog::CALL_TIMEOUT_MS);
        let reply = self.client.call(ask, wait).ok()?;
        (reply.result == AuthResult::Authorized).then_some(Approval {
            grant: reply.grant,
            asked_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{find, Risk, TOOLS};

    fn whose(tool: &str, args: &[(&str, &str)], panel: Option<&str>) -> By {
        by(&ActionSubject::new(tool, args), |_| {
            panel.map(str::to_owned)
        })
    }

    #[test]
    fn the_password_is_for_what_an_administrator_decides() {
        for tool in ["build_package", "install_package"] {
            assert_eq!(whose(tool, &[], None), By::Administrator, "{tool}");
            assert_eq!(find(tool).unwrap().risk, Risk::Dangerous);
        }
        let set = [("key", "a.b"), ("value", "true")];
        for panel in SENSITIVE_PANELS {
            assert_eq!(whose("setting_set", &set, Some(panel)), By::Administrator);
        }
        // a setting nobody knows is never the easier question
        assert_eq!(whose("setting_set", &set, None), By::Administrator);
        assert_eq!(whose("setting_set", &set, Some("appearance")), By::Person);
    }

    #[test]
    fn everything_else_the_person_allows_or_denies() {
        let others = TOOLS.iter().map(|t| t.name);
        for tool in others.filter(|t| *t != "setting_set" && !ADMINISTRATIVE.contains(t)) {
            assert_eq!(whose(tool, &[], None), By::Person, "{tool}");
        }
        for tool in ["open_app", "set_volume", "close_app", "see_screen"] {
            assert!(find(tool).is_some(), "{tool}");
        }
    }
}
