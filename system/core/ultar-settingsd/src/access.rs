//! Who may change what: the bus policy decides which identities reach
//! `settings.set` at all (enforced by the broker) and which of them count
//! as administrators (asked here); the risk class of a setting decides
//! whether administrator rights are needed.

use crate::schema::{InstanceKind, Panel, SettingDef};
use std::sync::{Arc, Mutex, PoisonError};
use ultar_bus::messages::agent::OWN_SETTINGS;
use ultar_bus::{Identity, Policy};

/// The pseudo method whose call right marks an administrator: an identity
/// that the bus policy allows to call `settings.admin` may change
/// `AdminOnly` settings and report displays. The method itself does not
/// exist; calling it answers `UnknownMethod`.
pub const ADMIN_METHOD: &str = "admin";
/// Name of the settings service on the bus.
pub const SERVICE: &str = "settings";
/// Bus identity of the helper (`ultar-agentd`). It may call `settings.set`
/// (bus policy), but never on its own settings or on a right per app or per
/// device ([`Caller::may_write`], PRE-PRODUCTION-REMEDIATION-PLAN 5.2, S-04).
pub const HELPER: &str = "system.agentd";

/// Decides whether an authenticated bus identity is an administrator.
pub trait Access: Send {
    /// `true` when `identity` may change `AdminOnly` settings.
    fn is_admin(&self, identity: &str) -> bool;
}

/// Administrator rights straight from the bus policy file.
#[derive(Clone, Debug)]
pub struct PolicyAccess(pub Policy);

impl Access for PolicyAccess {
    fn is_admin(&self, identity: &str) -> bool {
        Identity::new(identity)
            .is_ok_and(|identity| self.0.may_call(&identity, SERVICE, ADMIN_METHOD))
    }
}

/// An [`Access`] that is replaced while the service runs, when the policy
/// is read again after `SIGHUP` (review round 3, R3-P1): revoking an
/// administrator needs no restart.
#[derive(Clone)]
pub struct Reloadable(Arc<Mutex<Box<dyn Access>>>);

impl Reloadable {
    /// Starts with `access`.
    pub fn new(access: Box<dyn Access>) -> Self {
        Self(Arc::new(Mutex::new(access)))
    }

    /// Applies `access` to every following decision.
    pub fn replace(&self, access: Box<dyn Access>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = access;
    }
}

impl Access for Reloadable {
    fn is_admin(&self, identity: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_admin(identity)
    }
}

/// Everybody is an administrator (development, single-user appliances).
#[derive(Clone, Copy, Debug, Default)]
pub struct AllowAll;

impl Access for AllowAll {
    fn is_admin(&self, _identity: &str) -> bool {
        true
    }
}

/// The Settings app's bus identity.
pub const SETTINGS_APP: &str = "app.settings";

/// `AdminOnly` settings the Settings app may still set: the service that follows each asks an
/// administrator's password in the system dialog itself before it acts, and sets the setting back
/// when nobody confirmed (`sharing.ssh`: `ultar-sshd schalter`, grant with action subject, nonce
/// used once). The app holds no `settings.admin`; without this list the switch could not be
/// turned on from Settings at all (G1, 14.12.2026). Never the helper, never another app.
pub const CONFIRMED_BY_SERVICE: [&str; 1] = ["sharing.ssh"];

/// The party a request comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    /// Identity as authenticated by the bus broker.
    pub identity: String,
    /// Whether the identity has administrator rights.
    pub admin: bool,
}

impl Caller {
    /// Looks the identity's rights up.
    pub fn new(identity: &str, access: &dyn Access) -> Self {
        Self {
            identity: identity.to_owned(),
            admin: access.is_admin(identity),
        }
    }

    /// A caller with administrator rights (in-process use, tests).
    pub fn admin(identity: &str) -> Self {
        Self {
            identity: identity.to_owned(),
            admin: true,
        }
    }

    /// A caller without administrator rights.
    pub fn user(identity: &str) -> Self {
        Self {
            identity: identity.to_owned(),
            admin: false,
        }
    }

    /// Whether this caller passes the `AdminOnly` check for `def`: an administrator, or the
    /// Settings app for a setting whose service asks an administrator itself
    /// ([`CONFIRMED_BY_SERVICE`]).
    pub fn passes_admin(&self, def: &SettingDef) -> bool {
        self.admin || (self.identity == SETTINGS_APP && CONFIRMED_BY_SERVICE.contains(&def.key))
    }

    /// Whether `def` is open to this caller once an administrator confirmed it: an administrator
    /// at once, the Settings app after the administrator's password in the system dialog
    /// (the service asks, `server` [`crate::server`]; G1 15.12.2026: the main user switches
    /// every administrator setting with his own password instead of a root console).
    pub fn admin_reachable(&self, def: &SettingDef) -> bool {
        self.passes_admin(def) || self.identity == SETTINGS_APP
    }

    /// Whether a change of `def` by this caller waits for an administrator's password: an
    /// `AdminOnly` setting the Settings app asks for, unless its own service confirms it.
    pub fn needs_confirmation(&self, def: &SettingDef) -> bool {
        def.risk == crate::schema::Risk::AdminOnly
            && !self.passes_admin(def)
            && self.identity == SETTINGS_APP
    }

    /// Whether this caller may change the setting `def` at all, before the
    /// risk class is looked at. The helper never changes what widens its own
    /// reach: its own settings (panel "assistant", keys `assistant.*`) and
    /// every setting kept per app or per paired device (`apps.right.<id>.*`,
    /// `mesh.device.<id>.*`, …) – those are the person's decisions, taken in
    /// Settings. The helper refuses them itself too; this is the check that
    /// holds when the helper is compromised (S-04).
    pub fn may_write(&self, def: &SettingDef) -> bool {
        self.identity != HELPER
            || !(def.panel == Panel::Assistant
                || def.key.starts_with(OWN_SETTINGS)
                || def.instance == InstanceKind::App)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: &str = r#"
[[rule]]
identity = "app.*"
call = ["settings.get", "settings.set"]

[[rule]]
identity = "app.settings"
call = ["settings.*"]

[[rule]]
identity = "system.displayd"
call = ["settings.admin", "settings.set_displays"]
"#;

    #[test]
    fn admin_right_comes_from_the_bus_policy() {
        let access = PolicyAccess(Policy::from_toml_str(POLICY).unwrap());
        assert!(access.is_admin("app.settings"));
        assert!(access.is_admin("system.displayd"));
        assert!(!access.is_admin("app.game"));
        assert!(!access.is_admin("stranger"));
        assert!(!access.is_admin("not a valid identity"));
        assert!(!PolicyAccess(Policy::deny_all()).is_admin("app.settings"));
        assert!(PolicyAccess(Policy::allow_all()).is_admin("anyone"));
        assert!(AllowAll.is_admin("anyone"));
    }

    #[test]
    fn caller_constructors() {
        let access = PolicyAccess(Policy::from_toml_str(POLICY).unwrap());
        assert!(Caller::new("app.settings", &access).admin);
        assert!(!Caller::new("app.game", &access).admin);
        assert!(Caller::admin("x").admin);
        assert_eq!(
            Caller::user("x"),
            Caller {
                identity: "x".into(),
                admin: false
            }
        );
    }

    #[test]
    fn only_the_settings_app_passes_for_a_setting_its_service_confirms() {
        use crate::schema::Risk;
        let ssh = SettingDef::flag("sharing.ssh", Panel::Sharing, false).risk(Risk::AdminOnly);
        let remote =
            SettingDef::flag("sharing.remote_control", Panel::Sharing, false).risk(Risk::AdminOnly);
        assert!(Caller::user(SETTINGS_APP).passes_admin(&ssh));
        // another AdminOnly setting: still an administrator only
        assert!(!Caller::user(SETTINGS_APP).passes_admin(&remote));
        // never the helper, never another app
        assert!(!Caller::user(HELPER).passes_admin(&ssh));
        assert!(!Caller::user("app.terminal").passes_admin(&ssh));
        assert!(Caller::admin("system.admin").passes_admin(&remote));
    }

    #[test]
    fn a_replaced_policy_applies_to_the_next_decision() {
        let access = Reloadable::new(Box::new(AllowAll));
        let shared = access.clone();
        assert!(access.is_admin("app.settings"));
        shared.replace(Box::new(PolicyAccess(Policy::deny_all())));
        assert!(!access.is_admin("app.settings"));
    }
}
