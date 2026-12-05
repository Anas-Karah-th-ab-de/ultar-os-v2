//! The signs of the system in the bar (UI plan §3.3, rule R8): the recording marks and the
//! shield. Everything comes from the services that know – the camera service
//! (`sensor.camera`), the sound server (`audio.mic_state`), the mesh (`mesh.view_state`),
//! ultar-init (`security.state`) and settingsd (`privacy.allow_unsigned_packages`) – never
//! from an app. The marks over everything are the compositor's; the shell passes them on
//! (`Request::SensorMarks`) and offers who uses what, with "Stop".

use ultar_bus::messages::agent_marks::Operating;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::launcher::launcher_id;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::security::{self, SecurityFacts, SecurityInputs};
use ultar_bus::messages::sensor::CameraUse;
use ultar_surface::proto::{Sensors, ShellWindow};

/// The setting whose "on" lets packages without a signature in (a line of the shield).
pub const UNSIGNED: &str = "privacy.allow_unsigned_packages";

/// A sensor somebody uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sensor {
    /// The camera (green).
    Camera,
    /// The microphone (orange).
    Microphone,
    /// The screen, seen from another device (blue).
    Screen,
    /// This device sees or controls another device's screen (blue, S34: on both devices).
    Viewing,
}

impl Sensor {
    /// Catalog key of its name.
    pub const fn key(self) -> &'static str {
        match self {
            Sensor::Camera => "desk.signs.camera",
            Sensor::Microphone => "desk.signs.microphone",
            Sensor::Screen => "desk.signs.screen",
            Sensor::Viewing => "desk.signs.viewing",
        }
    }

    /// A session of the mesh's remote view: "Stop" ends it for both devices.
    pub const fn remote(self) -> bool {
        matches!(self, Sensor::Screen | Sensor::Viewing)
    }
}

/// Who uses what: an app (its launcher id) or a device of the mesh (its name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// The sensor.
    pub sensor: Sensor,
    /// The app's launcher id, or the device's name.
    pub name: String,
    /// An app (its windows can be closed); else a device.
    pub app: bool,
}

/// What the signs are built from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Signs {
    /// `audio.mic_state`.
    pub mic: MicState,
    /// `sensor.camera` (only a valid report is kept).
    pub camera: CameraUse,
    /// `mesh.view_state`.
    pub view: ViewState,
    /// `security.state`, if reported.
    pub facts: Option<SecurityFacts>,
    /// `privacy.allow_unsigned_packages`, if known.
    pub unsigned: Option<bool>,
    /// The marks last passed to the compositor.
    pub sent: Option<Sensors>,
    /// `agent.operating`: the app the helper operates in the step running now.
    pub helper_app: Option<String>,
    /// The windows the compositor was told to mark "Helper".
    pub helper_marked: std::collections::BTreeSet<u32>,
}

impl Signs {
    /// Keeps a camera report – only one the camera service makes.
    pub fn set_camera(&mut self, report: CameraUse) {
        self.camera = if report.is_valid() {
            report
        } else {
            CameraUse::default()
        };
    }

    /// The recording marks now.
    pub fn sensors(&self) -> Sensors {
        Sensors {
            camera: self.camera.in_use(),
            microphone: self.mic.in_use,
            screen: self.view.watched_by.is_some() || self.view.watching.is_some(),
        }
    }

    /// The marks to pass on, when they changed since the last time.
    pub fn take_change(&mut self) -> Option<Sensors> {
        let now = self.sensors();
        (self.sent != Some(now)).then(|| {
            self.sent = Some(now);
            now
        })
    }

    /// Who uses what, camera first.
    pub fn users(&self) -> Vec<User> {
        let app = |sensor, name: &str| User {
            sensor,
            name: name.to_owned(),
            app: true,
        };
        let mut users: Vec<User> = self
            .camera
            .apps
            .iter()
            .map(|a| app(Sensor::Camera, a))
            .collect();
        if self.mic.in_use {
            users.extend(self.mic.users.iter().map(|identity| {
                // the sound server names bus identities: `app.<id>` is an app
                match identity.strip_prefix("app.") {
                    Some(id) => app(Sensor::Microphone, id),
                    None => User {
                        sensor: Sensor::Microphone,
                        name: identity.clone(),
                        app: false,
                    },
                }
            }));
        }
        let views = [
            (Sensor::Screen, &self.view.watched_by),
            (Sensor::Viewing, &self.view.watching),
        ];
        for (sensor, device) in views {
            if let Some(device) = device {
                users.push(User {
                    sensor,
                    name: device.clone(),
                    app: false,
                });
            }
        }
        users
    }

    /// What the security overview is built from (the updater's state is Settings' part).
    pub fn security(&self) -> SecurityInputs {
        SecurityInputs {
            facts: self.facts,
            unsigned_allowed: self.unsigned,
            update: None,
        }
    }

    /// The shield's dot: a line of the overview needs the person.
    pub fn attention(&self) -> bool {
        security::needs_attention(&self.security())
    }

    /// The helper's report: the app of its step (an invalid report marks nothing).
    pub fn set_operating(&mut self, report: &Operating) {
        self.helper_app = report.app().map(str::to_owned);
    }

    /// The badges "Helper" to pass on now: `(window, marked)` for every window whose mark
    /// changes – the windows of the operated app get it, every other window loses it.
    pub fn helper_changes(&mut self, windows: &[ShellWindow]) -> Vec<(u32, bool)> {
        let wanted: std::collections::BTreeSet<u32> = windows
            .iter()
            .filter(|w| Some(launcher_id(&w.app_id)) == self.helper_app.as_deref())
            .map(|w| w.id)
            .collect();
        let gone = self.helper_marked.difference(&wanted).map(|w| (*w, false));
        let new = wanted.difference(&self.helper_marked).map(|w| (*w, true));
        let changes: Vec<(u32, bool)> = gone.chain(new).collect();
        // a window that closed needs no word: the compositor forgets it with the window
        let open: std::collections::BTreeSet<u32> = windows.iter().map(|w| w.id).collect();
        self.helper_marked = wanted;
        changes
            .into_iter()
            .filter(|(w, on)| *on || open.contains(w))
            .collect()
    }

    /// The lock screen's line "Encrypted · start chain checked" – only when proven.
    pub fn lock_line(&self) -> bool {
        security::lock_line(self.facts.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_the_reports_and_are_passed_on_once() {
        let mut s = Signs::default();
        assert_eq!(s.take_change(), Some(Sensors::default()), "the first state");
        assert_eq!(s.take_change(), None);
        s.set_camera(CameraUse::of(["foreign.apk-scan"]));
        s.mic = MicState {
            in_use: true,
            users: vec!["app.recorder".into(), "system.voiced".into()],
        };
        s.view.watched_by = Some("KM One".into());
        let all = Sensors {
            camera: true,
            microphone: true,
            screen: true,
        };
        assert_eq!(s.take_change(), Some(all));
        let users = s.users();
        assert_eq!(users.len(), 4);
        assert_eq!(
            (users[0].sensor, users[0].name.as_str()),
            (Sensor::Camera, "foreign.apk-scan")
        );
        assert!(users[1].app && users[1].name == "recorder");
        assert!(!users[2].app && users[3].sensor == Sensor::Screen);
        // a report the camera service never makes is nothing known
        s.set_camera(CameraUse {
            apps: vec!["b".into(), "a".into()],
        });
        assert!(!s.sensors().camera);
    }

    #[test]
    fn s34_the_viewing_device_shows_the_blue_mark_too() {
        let mut s = Signs::default();
        s.view.watching = Some("Office PC".into());
        assert!(
            s.sensors().screen,
            "the device that views shows the mark as well"
        );
        let users = s.users();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].sensor, Sensor::Viewing);
        assert!(users[0].sensor.remote() && users[0].name == "Office PC");
        assert!(!Sensor::Camera.remote());
    }

    #[test]
    fn the_shield_never_claims_what_is_not_proven() {
        let mut s = Signs::default();
        assert!(!s.attention() && !s.lock_line());
        s.unsigned = Some(true);
        assert!(s.attention(), "S24: unsigned packages allowed");
        s.unsigned = Some(false);
        assert!(!s.attention());
        s.facts = Some(SecurityFacts {
            encrypted: Some(true),
            boot_verified: None,
            firewall: None,
            ..SecurityFacts::default()
        });
        assert!(!s.lock_line(), "S25: the start chain is not proven");
        s.facts = Some(SecurityFacts {
            encrypted: Some(true),
            boot_verified: Some(true),
            firewall: None,
            ..SecurityFacts::default()
        });
        assert!(s.lock_line());
    }
}
