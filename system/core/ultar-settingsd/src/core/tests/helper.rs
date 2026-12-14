//! The helper (`system.agentd`) reaches `settings.set` through the bus policy, but the service
//! itself refuses what would widen the helper's reach (S-04, PRE-PRODUCTION-REMEDIATION-PLAN
//! 5.2) – even with administrator rights – and lists those settings as not writable to it.

use super::super::testkit::*;
use super::super::*;
use crate::access::{Caller, HELPER};
use crate::value::Value;

/// Its own settings and every right per app or per paired device.
const CLOSED: [(&str, Value); 8] = [
    ("assistant.act", Value::Bool(true)),
    ("assistant.enabled", Value::Bool(true)),
    ("assistant.reach.settings", Value::Bool(false)),
    ("assistant.history_days", Value::Int(365)),
    ("apps.right.mail.camera", Value::Bool(true)),
    ("apps.right.mail.files", Value::Bool(true)),
    ("mesh.device.pc.control", Value::Bool(true)),
    ("notifications.app.mail.lock_screen", Value::Bool(false)),
];

#[test]
fn the_helper_never_changes_its_own_settings_or_rights_per_app() {
    let kit = Kit::new("core-helper");
    let mut core = kit.open();
    for (key, value) in CLOSED {
        for caller in [Caller::user(HELPER), Caller::admin(HELPER)] {
            let refused = Err(SettingsError::NotPermitted);
            assert_eq!(core.set(&caller, key, value.clone()), refused, "{key}");
            assert_eq!(core.reset(&caller, key), refused, "{key}");
        }
        // The person (here the settings app) changes them as before.
        assert_eq!(core.set(&admin(), key, value), Ok(true), "{key}");
    }
    // Everything else stays open to the helper as to any caller without administrator rights.
    let helper = Caller::user(HELPER);
    assert_eq!(
        core.set(&helper, "appearance.theme", Value::text("light")),
        Ok(true)
    );
    assert_eq!(
        core.set(
            &helper,
            "datetime.timezone.name",
            Value::text("Europe/Berlin")
        ),
        Err(SettingsError::NotPermitted)
    );
}

#[test]
fn the_helper_sees_its_own_settings_as_not_writable() {
    let kit = Kit::new("core-helper-list");
    let core = kit.open();
    let writable = |caller: &Caller, key: &str| {
        let panels = core.list(caller, None).unwrap();
        let mut items = panels.into_iter().flat_map(|p| p.items);
        items.find(|i| i.key == key).map(|i| i.writable)
    };
    let helper = Caller::user(HELPER);
    assert_eq!(writable(&helper, "assistant.act"), Some(false));
    assert_eq!(writable(&helper, "apps.right.<id>.camera"), Some(false));
    assert_eq!(writable(&helper, "appearance.theme"), Some(true));
    assert_eq!(writable(&admin(), "assistant.act"), Some(true));
}

#[test]
fn the_settings_app_sets_the_ssh_switch_and_nobody_else_without_admin() {
    // sharing.ssh is AdminOnly; its service (ultar-sshd schalter) asks an administrator itself,
    // so the Settings app may set it without settings.admin (access.rs CONFIRMED_BY_SERVICE)
    let kit = Kit::new("core-ssh-switch");
    let mut core = kit.open();
    let app = Caller::user(crate::access::SETTINGS_APP);
    let writable = |core: &Core, caller: &Caller, key: &str| {
        let panels = core.list(caller, None).unwrap();
        let mut items = panels.into_iter().flat_map(|p| p.items);
        items.find(|i| i.key == key).map(|i| i.writable)
    };
    assert_eq!(writable(&core, &app, "sharing.ssh"), Some(true));
    // every other AdminOnly setting: shown writable to the app (the service asks an administrator
    // first, server/confirm.rs), refused when set without that confirmation (below)
    assert_eq!(writable(&core, &app, "sharing.remote_control"), Some(true));
    assert_eq!(
        writable(&core, &Caller::user(HELPER), "sharing.ssh"),
        Some(false)
    );
    assert_eq!(core.set(&app, "sharing.ssh", Value::Bool(true)), Ok(true));
    for other in [Caller::user(HELPER), Caller::user("app.terminal")] {
        assert_eq!(
            core.set(&other, "sharing.ssh", Value::Bool(false)),
            Err(SettingsError::NotPermitted)
        );
    }
    assert_eq!(
        core.set(&app, "sharing.remote_control", Value::Bool(true)),
        Err(SettingsError::NotPermitted)
    );
}
