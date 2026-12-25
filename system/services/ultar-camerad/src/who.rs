//! Which apps may have pictures: whom the person is asked about here, and whom somebody else asked
//! about already.

use crate::grants::Grants;
use ultar_bus::messages::launcher::AppStatus;

/// The launcher profile of apps from other systems.
pub const PROFILE: &str = "app.foreign";
/// The launcher profile of the system's own apps (the camera app): installed with the
/// system, signed by it; the launcher gives the socket's directory only to those that
/// declare the camera.
pub const NATIVE: &str = "app.system";
/// Profile and publisher of the apps made on this device (the App-Builder's, `local.<name>`):
/// the only ones of that profile the launcher lets declare the camera.
const MADE_HERE: (&str, &str) = ("app.standard", "local.");

/// Whether `app` is asked about in the system dialog here: one of the system or one made on this
/// device.
fn asked_here(app: &AppStatus) -> bool {
    app.profile == NATIVE || (app.profile == MADE_HERE.0 && app.app.starts_with(MADE_HERE.1))
}

/// The user ids of the apps that may have pictures, each with its launcher id: the system's
/// own apps and those made on this device the person allowed the camera here (`grants`, asked in
/// the system dialog), and the installed apps from other systems the person allowed the camera
/// (`cameras`: their launcher ids, from the service that asked the person). An app of another
/// publisher is never in it, whatever `cameras` names.
pub fn allowed(apps: &[AppStatus], cameras: &[String], grants: &Grants) -> Vec<(u32, String)> {
    let of = |a: &&AppStatus| {
        (a.profile == PROFILE && cameras.contains(&a.app))
            || (asked_here(a) && grants.allows(&a.app))
    };
    apps.iter()
        .filter(of)
        .map(|a| (a.uid, a.app.clone()))
        .collect()
}

/// The launcher id of a system app's bus identity (`app.camera` → `camera`); `None` for a
/// service or anything else.
pub fn app_of_caller(caller: &str) -> Option<&str> {
    caller
        .strip_prefix("app.")
        .filter(|id| crate::grants::id_ok(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::sysdialog::Decision;

    fn app(id: &str, uid: u32, profile: &str) -> AppStatus {
        AppStatus {
            app: id.into(),
            uid,
            profile: profile.into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes: None,
        }
    }

    #[test]
    fn only_the_system_apps_and_allowed_apps_from_other_systems_are_in_the_list() {
        let apps = [
            app("camera", 20_001, "app.system"),
            app("foreign.apk-scan", 20_007, PROFILE),
            app("foreign.apk-chat", 20_008, PROFILE),
            app("foreign.deb-cheese", 20_009, PROFILE),
        ];
        let named = ["foreign.apk-scan".to_owned(), "camera".to_owned()];
        let camera_app = (20_001, "camera".to_owned());
        let mut yes = Grants::default();
        assert_eq!(
            allowed(&apps, &named, &yes),
            vec![(20_007, "foreign.apk-scan".to_owned())],
            "the system's camera app only after the person said yes"
        );
        yes.decide("camera", Some(Decision::AllowAlways));
        assert_eq!(
            allowed(&apps, &named, &yes),
            vec![camera_app.clone(), (20_007, "foreign.apk-scan".to_owned())],
            "the system's camera app, and only the named app of another system"
        );
        assert_eq!(allowed(&apps, &[], &yes), vec![camera_app], "taken back");
        let standard = [
            app("game", 20_002, "app.standard"),
            app("acme.local", 20_003, "app.standard"),
            app("local.lager", 20_004, "app.standard"),
        ];
        let mut all = Grants::default();
        for a in &standard {
            all.decide(&a.app, Some(Decision::AllowAlways));
        }
        assert_eq!(
            allowed(&standard, &["game".to_owned()], &all),
            vec![(20_004, "local.lager".to_owned())],
            "of that profile only an app made on this device"
        );
        assert!(allowed(&standard, &[], &Grants::default()).is_empty());
        assert!(allowed(&[], &named, &yes).is_empty(), "not installed");
    }

    #[test]
    fn only_a_system_app_is_asked_about() {
        assert_eq!(app_of_caller("app.camera"), Some("camera"));
        assert_eq!(app_of_caller("system.calld"), None);
        assert_eq!(app_of_caller("app."), None);
        assert_eq!(app_of_caller("app.a/b"), None);
    }
}
