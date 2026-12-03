//! When the screens go dark without input: the setting `power.screen_off_after` (seconds,
//! 0 = never) becomes `Request::ConfigureIdle`, so a change in Settings › Power takes effect
//! at once. And whether a window dragged to an edge docks there: `windows.edge_snap` becomes
//! `Request::ConfigureWindows`.

use ultar_bus::messages::settings::SettingValue;
use ultar_surface::proto::{Request, MAX_SCREEN_OFF_S};

/// Setting: seconds without input before the screens are switched off.
pub const SCREEN_OFF_AFTER: &str = "power.screen_off_after";
/// The settings panel that holds it (read when the compositor comes).
pub const PANELS: [&str; 2] = ["power", "windows"];
/// Setting: a window dragged to an edge of the screen docks there.
pub const EDGE_SNAP: &str = "windows.edge_snap";

/// What the compositor was last told (or should be).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleSettings {
    /// Seconds until the screens go dark; `None` until the settings service said a value
    /// (nothing is sent before: the compositor keeps its screens on).
    pub screen_off_s: Option<u32>,
    /// Windows dock at the edges; `None` until the settings service said so.
    pub edge_snap: Option<bool>,
}

impl IdleSettings {
    /// Takes a setting that changed; `true` when it was this one and differs from what is
    /// known. A value outside the range falls to its nearest end.
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = *self;
        if let (SCREEN_OFF_AFTER, SettingValue::Integer(v)) = (key, value) {
            let seconds = (*v).clamp(0, i64::from(MAX_SCREEN_OFF_S));
            self.screen_off_s = u32::try_from(seconds).ok();
        }
        if let (EDGE_SNAP, SettingValue::Flag(on)) = (key, value) {
            self.edge_snap = Some(*on);
        }
        *self != before
    }

    /// The request that puts the value into effect (none until a value came).
    pub fn requests(&self) -> Vec<Request> {
        let idle = (self.screen_off_s).map(|screen_off_s| Request::ConfigureIdle { screen_off_s });
        let windows = (self.edge_snap).map(|edge_snap| Request::ConfigureWindows { edge_snap });
        idle.into_iter().chain(windows).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_becomes_the_request_once_it_is_known() {
        let mut idle = IdleSettings::default();
        assert!(
            idle.requests().is_empty(),
            "nothing before the service said"
        );
        assert!(!idle.on_changed("power.mode", &SettingValue::Integer(5)));
        assert!(idle.on_changed(SCREEN_OFF_AFTER, &SettingValue::Integer(300)));
        assert_eq!(
            idle.requests(),
            vec![Request::ConfigureIdle { screen_off_s: 300 }]
        );
        assert!(!idle.on_changed(SCREEN_OFF_AFTER, &SettingValue::Integer(300)));
        assert!(idle.on_changed(SCREEN_OFF_AFTER, &SettingValue::Integer(0)));
        assert_eq!(
            idle.requests(),
            vec![Request::ConfigureIdle { screen_off_s: 0 }]
        );
        idle.on_changed(SCREEN_OFF_AFTER, &SettingValue::Integer(9_999_999));
        assert_eq!(idle.screen_off_s, Some(MAX_SCREEN_OFF_S));
        assert!(idle.on_changed(EDGE_SNAP, &SettingValue::Flag(false)));
        assert_eq!(
            idle.requests().last(),
            Some(&Request::ConfigureWindows { edge_snap: false })
        );
    }
}
