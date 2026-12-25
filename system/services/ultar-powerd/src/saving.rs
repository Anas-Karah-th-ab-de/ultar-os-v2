//! Which profile is in effect (`power.state`): the one the person chose (`power.mode`), or saving
//! while the device runs on a battery that is low (`power.auto_saver.*`). It ends by itself when
//! the device is plugged in or the battery is fuller again; the person's choice is never written.

use ultar_bus::messages::power::{PowerProfile, PowerSource, PowerState};
use ultar_bus::messages::settings::SettingValue;

/// Setting: the profile the person chose.
const MODE: &str = "power.mode";
/// Setting: save by itself at a low battery.
const AUTO: &str = "power.auto_saver.enabled";
/// Setting: the battery level at which that begins.
const BELOW: &str = "power.auto_saver.percent";
/// The settings followed here.
pub const KEYS: [&str; 3] = [MODE, AUTO, BELOW];

/// What the settings said, and what was passed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saving {
    mode: PowerProfile,
    auto: bool,
    below: u8,
    /// The settings service has answered.
    pub known: bool,
    /// The profile init gave the kernel last.
    pub told: Option<PowerProfile>,
    /// Init is being asked right now.
    pub telling: bool,
}

impl Default for Saving {
    /// The defaults of the settings' schema.
    fn default() -> Saving {
        Saving {
            mode: PowerProfile::Balanced,
            auto: true,
            below: 20,
            known: false,
            told: None,
            telling: false,
        }
    }
}

impl Saving {
    /// Takes one of [`KEYS`]; an unknown word, a wrong type or a level out of range changes
    /// nothing.
    pub fn on_setting(&mut self, key: &str, value: &SettingValue) {
        match (key, value) {
            (MODE, SettingValue::Text(word)) => match word.as_str() {
                "performance" => self.mode = PowerProfile::Performance,
                "balanced" => self.mode = PowerProfile::Balanced,
                "saver" => self.mode = PowerProfile::Saver,
                _ => {}
            },
            (AUTO, SettingValue::Flag(on)) => self.auto = *on,
            (BELOW, SettingValue::Integer(level)) => {
                let level = u8::try_from(*level).ok().filter(|l| (5..=50).contains(l));
                self.below = level.unwrap_or(self.below);
            }
            _ => {}
        }
    }

    /// The profile in effect for the device in `state`.
    pub fn profile(&self, state: &PowerState) -> PowerProfile {
        let low = state.battery_percent.is_some_and(|p| p <= self.below);
        if self.auto && low && state.source == PowerSource::Battery {
            return PowerProfile::Saver;
        }
        self.mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::power::ThermalLevel;

    fn device(source: PowerSource, battery_percent: Option<u8>) -> PowerState {
        PowerState {
            source,
            battery_percent,
            charging: false,
            profile: PowerProfile::Balanced,
            thermal: ThermalLevel::Normal,
        }
    }

    #[test]
    fn a_low_battery_saves_until_the_device_is_plugged_in() {
        let mut s = Saving::default();
        let battery = |percent| device(PowerSource::Battery, Some(percent));
        assert_eq!(s.profile(&battery(21)), PowerProfile::Balanced);
        assert_eq!(s.profile(&battery(20)), PowerProfile::Saver);
        let plugged = device(PowerSource::External, Some(5));
        assert_eq!(s.profile(&plugged), PowerProfile::Balanced);
        s.on_setting(MODE, &SettingValue::Text("performance".into()));
        assert_eq!(s.profile(&battery(90)), PowerProfile::Performance);
        assert_eq!(s.profile(&battery(9)), PowerProfile::Saver);
        s.on_setting(BELOW, &SettingValue::Integer(5));
        assert_eq!(s.profile(&battery(9)), PowerProfile::Performance);
        s.on_setting(AUTO, &SettingValue::Flag(false));
        assert_eq!(s.profile(&battery(1)), PowerProfile::Performance);
    }

    #[test]
    fn anything_else_changes_nothing() {
        let mut s = Saving::default();
        s.on_setting(MODE, &SettingValue::Text("turbo".into()));
        s.on_setting(MODE, &SettingValue::Integer(1));
        for level in [0, 4, 51, 1000, -20] {
            s.on_setting(BELOW, &SettingValue::Integer(level));
        }
        s.on_setting("power.charge_limit.percent", &SettingValue::Integer(30));
        assert_eq!(s, Saving::default());
        // a desktop computer has no battery that could be low
        let desk = device(PowerSource::External, None);
        assert_eq!(s.profile(&desk), PowerProfile::Balanced);
    }
}
