//! What the cards do beside connecting (OFFEN-PLAN 4.3e), after two settings: save power while
//! nothing happens, and keep to the rules of the country the firmware names. Both are off as
//! delivered, until they are proven on the device: the station stays awake, a network of its own
//! begins only where that is free everywhere in the world.

use super::core::WifiCore;
use ultar_bus::messages::settings::SettingValue;

/// The station dozes between the beacons.
pub const POWER: &str = "developer.wifi_power_save";
/// Search, width and networks of its own follow the rules of the country.
pub const COUNTRY: &str = "developer.wifi_country";
/// Both.
pub const KEYS: [&str; 2] = [POWER, COUNTRY];

/// The two settings; `None`: not heard of yet, the card stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Care {
    /// [`POWER`].
    pub save_power: Option<bool>,
    /// [`COUNTRY`].
    pub country: Option<bool>,
}

impl Care {
    /// A setting was read or changed; `true`: the cards have to know.
    pub fn on_setting(&mut self, key: &str, value: &SettingValue) -> bool {
        let of = match key {
            POWER => &mut self.save_power,
            COUNTRY => &mut self.country,
            _ => return false,
        };
        let SettingValue::Flag(on) = value else {
            return false;
        };
        of.replace(*on) != Some(*on)
    }
}

impl WifiCore {
    /// Tells its card. One that knows nothing of it goes on as before: a kernel without these
    /// commands, or one that keeps to the country's rules anyway (Linux).
    pub(super) fn care(&mut self, care: Care) {
        let (Some(driver), Some(card)) = (&mut self.driver, &self.iface) else {
            return;
        };
        if let Some(on) = care.save_power {
            let _ = driver.save_power(card.index, on);
        }
        if let Some(on) = care.country {
            let _ = driver.follow_country(card.index, on);
        }
    }
}

#[cfg(test)]
#[path = "care_tests.rs"]
mod tests;
