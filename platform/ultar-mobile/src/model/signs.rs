//! The signs of the system on the phone (UI plan §3.3, rule R8): the recording marks and the
//! shield. Same sources and same rules as the desktop – the camera service (`sensor.camera`),
//! the sound server (`audio.mic_state`), the mesh (`mesh.view_state`) and ultar-init
//! (`security.state`) – never an app. The marks themselves are drawn by the compositor over
//! everything (the shell passes them on with `Request::SensorMarks`); the status bar keeps
//! their place free, the quick settings name who uses what and offer "Stop".

use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::security::{self, SecurityFacts, SecurityInputs};
use ultar_bus::messages::sensor::CameraUse;
use ultar_surface::proto::Sensors;

/// A sensor somebody uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sensor {
    /// The camera (green).
    Camera,
    /// The microphone (orange).
    Microphone,
    /// The screen, seen from another device (blue).
    Screen,
}

impl Sensor {
    /// Catalog key of the line "Camera: {name}".
    pub const fn key(self) -> &'static str {
        match self {
            Sensor::Camera => "mobile.signs.camera",
            Sensor::Microphone => "mobile.signs.microphone",
            Sensor::Screen => "mobile.signs.screen",
        }
    }
}

/// Who uses what: an app (its launcher id) or a device of the mesh (its name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// The sensor.
    pub sensor: Sensor,
    /// The app's launcher id, or the device's name.
    pub name: String,
    /// An app (it can be closed); else a device (its view is ended).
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
    /// The marks last passed to the compositor.
    pub sent: Option<Sensors>,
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
            screen: self.view.watched_by.is_some(),
        }
    }

    /// Somebody records now (the status bar keeps the marks' place free).
    pub fn recording(&self) -> bool {
        let s = self.sensors();
        s.camera || s.microphone || s.screen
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
        let mut users: Vec<User> = (self.camera.apps.iter())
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
        if let Some(device) = &self.view.watched_by {
            users.push(User {
                sensor: Sensor::Screen,
                name: device.clone(),
                app: false,
            });
        }
        users
    }

    /// The shield's dot: a line of the security overview needs the person (one rule for
    /// every surface: `ultar_bus::messages::security::needs_attention`).
    pub fn attention(&self) -> bool {
        security::needs_attention(&SecurityInputs {
            facts: self.facts,
            unsigned_allowed: None,
            update: None,
        })
    }

    /// The lock screen's line "Encrypted · start chain checked" – only when proven.
    pub fn lock_line(&self) -> bool {
        security::lock_line(self.facts.as_ref())
    }

    /// Whether the lock screen says "SSH access on" (OFFEN-PLAN 7.6).
    pub fn ssh_line(&self) -> bool {
        security::ssh_line(self.facts.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_the_reports_and_are_passed_on_once() {
        let mut s = Signs::default();
        assert!(!s.recording());
        assert_eq!(s.take_change(), Some(Sensors::default()), "the first state");
        assert_eq!(s.take_change(), None);
        s.set_camera(CameraUse::of(["camera"]));
        s.mic = MicState {
            in_use: true,
            users: vec!["app.recorder".into(), "system.voiced".into()],
        };
        s.view.watched_by = Some("ultar-pc".into());
        assert!(s.recording());
        let all = Sensors {
            camera: true,
            microphone: true,
            screen: true,
        };
        assert_eq!(s.take_change(), Some(all));
        let users = s.users();
        assert_eq!(users.len(), 4);
        assert_eq!(users[0].sensor, Sensor::Camera);
        assert!(users[1].app && users[1].name == "recorder");
        assert!(!users[2].app);
        assert_eq!(users[3].sensor, Sensor::Screen);
        // a report the camera service never makes is nothing known
        s.set_camera(CameraUse {
            apps: vec!["b".into(), "a".into()],
        });
        assert!(!s.sensors().camera);
    }

    #[test]
    fn the_shield_never_claims_what_is_not_proven() {
        let mut s = Signs::default();
        assert!(!s.attention() && !s.lock_line());
        s.facts = Some(SecurityFacts {
            unsigned_allowed: Some(true),
            ..SecurityFacts::default()
        });
        assert!(s.attention(), "S24: unsigned packages allowed");
        s.facts = Some(SecurityFacts {
            encrypted: Some(true),
            ..SecurityFacts::default()
        });
        assert!(!s.attention());
        assert!(!s.lock_line(), "S25: the start chain is not proven");
        s.facts = Some(SecurityFacts {
            encrypted: Some(true),
            boot_verified: Some(true),
            ..SecurityFacts::default()
        });
        assert!(s.lock_line());
    }
}
