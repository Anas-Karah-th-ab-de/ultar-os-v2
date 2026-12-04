//! Contract of the recording marks (UI plan §3.3, rule R8): who uses a sensor now, reported
//! by the one service that hands it out. The shell turns the reports into the marks the
//! compositor draws over everything (camera green, microphone orange, screen blue):
//!
//! | Sensor | Topic | Publisher |
//! |---|---|---|
//! | camera | `sensor.camera` | `ultar-camerad` (the stream socket of apps from other systems) |
//! | microphone | `audio.mic_state` ([`super::audio::MicState`]) | `ultar-audiod` |
//! | screen seen from another device | `mesh.view_state` ([`super::mesh_view::ViewState`]) | `ultar-mesh` |
//!
//! A screen capture of an app with the right `ui.capture` is marked by the compositor
//! itself. Only the named publisher may publish its topic (bus policy).

use super::app_set::{app_set, is_app_set};
use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// `sensor.camera` – the apps that get the camera's pictures now (retained; the launcher's
/// ids, sorted, each once, bounded). Empty: the camera is off.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CameraUse {
    /// The launcher's ids of those apps.
    pub apps: Vec<String>,
}

impl CameraUse {
    /// The report for the apps `ids` name.
    pub fn of<I: IntoIterator<Item = S>, S: AsRef<str>>(ids: I) -> Self {
        Self { apps: app_set(ids) }
    }

    /// Whether this is a report the camera service makes; the shell takes no other.
    pub fn is_valid(&self) -> bool {
        is_app_set(&self.apps)
    }

    /// Somebody uses the camera.
    pub fn in_use(&self) -> bool {
        !self.apps.is_empty()
    }
}

impl Message for CameraUse {
    const VERSION: u16 = 1;
}

impl Topic for CameraUse {
    const TOPIC: &'static str = "sensor.camera";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn camera_use_round_trips_as_a_checked_set() {
        let m = CameraUse::of(["foreign.apk-scan", "camera", "camera"]);
        assert_eq!(m.apps, ["camera", "foreign.apk-scan"]);
        assert!(m.in_use() && m.is_valid());
        assert_eq!(decode::<CameraUse>(&encode(&m).unwrap()).unwrap(), m);
        assert!(!CameraUse::default().in_use());
        assert_eq!(CameraUse::TOPIC, "sensor.camera");
    }
}
