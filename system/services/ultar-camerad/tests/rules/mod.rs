//! The bus rules of the tests of the process.

pub const NATIVE_POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed", "settings.changed", "session.state", "account.removed"]
call = ["launcher.list", "foreign.cameras", "sysdialog.permission"]
publish = ["sensor.camera"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.foreign"
register = ["foreign"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.camera"
call = ["camera.prepare"]

[[rule]]
identity = "app.settings"
call = ["camera.apps", "camera.forget"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

pub const SWITCH_POLICY: &str = r#"
[[rule]]
identity = "system.camerad"
register = ["camera"]
subscribe = ["foreign.changed", "settings.changed", "session.state", "account.removed"]
call = ["launcher.list", "foreign.cameras", "settings.get"]
publish = ["sensor.camera"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.foreign"
register = ["foreign"]
call = ["camera.prepare"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]
"#;
