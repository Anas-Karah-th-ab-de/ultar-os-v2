//! The picture of each display: the brightness the person set (backlight, or DDC/CI of a monitor),
//! its colour profile and the night light.
//!
//! * A display nobody has set a brightness for keeps its own; the setting then takes over what the
//!   display says, so that the slider starts where the display is.
//! * What was set is sent once – when the display comes and when the setting changes. A monitor whose
//!   own buttons are used, or that rounds to steps of its own, is not argued with.
//! * Without a profile and without night light nothing is worked on: the compositor shows pictures
//!   as they are. It is told so once for each display – it may still have the colours an earlier
//!   run of this service gave it.

use crate::colour::{warmth, Shows};
use crate::core::{Core, Ports};
use crate::night::{self, Night};
use crate::plan::Connected;
use crate::profiles::{Store, StoreError};
use std::collections::BTreeMap;
use ultar_bus::messages::display_service::PROFILE_OWN;
use ultar_bus::messages::settings::SettingValue;
use ultar_surface::proto::{OutputDetails, OutputId, Request};

/// Colour temperature that changes nothing.
const DAYLIGHT: u16 = 6500;
/// Longest wait for the night light in seconds: the computer may have slept or its clock been set.
const LOOK_S: u64 = 15 * 60;

/// The setting that says whether pictures are worked out for each display's own colours.
pub const MANAGEMENT: &str = "colour.management";

/// How the colours of a display are worked out; the empty profile at [`DAYLIGHT`]: not at all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Colours {
    profile: String,
    kelvin: u16,
}

/// What the compositor was told for one display.
#[derive(Debug, Default)]
struct Told {
    percent: Option<i64>,
    colours: Option<Colours>,
}

/// The pictures of all displays.
#[derive(Debug, Default)]
pub struct Pictures {
    night: Night,
    store: Store,
    told: BTreeMap<OutputId, Told>,
    next: Option<u64>,
}

/// Whether the display's own data are enough to work with.
pub fn own_colours(d: &OutputDetails) -> Option<Shows> {
    let p = &d.picture;
    Shows::own(p.primaries.as_ref()?, p.gamma_centi)
}

impl Pictures {
    /// With the profiles of `store`.
    pub fn new(store: Store) -> Pictures {
        Pictures {
            store,
            ..Pictures::default()
        }
    }

    /// The ids of the profiles.
    pub fn profiles(&self) -> Vec<String> {
        self.store.ids()
    }

    /// `display.add_profile`.
    pub fn add_profile(&mut self, data: &[u8]) -> Result<String, StoreError> {
        self.store.add(data)
    }

    /// `display.remove_profile`: connected displays that used it are automatic again.
    pub fn remove_profile(
        &mut self,
        id: &str,
        core: &mut Core,
        ports: &Ports<'_>,
    ) -> Result<(), StoreError> {
        self.store.remove(id)?;
        for key in core.connected().iter().map(profile_key).collect::<Vec<_>>() {
            if text(core.raw(&key)) == id {
                core.put(&key, SettingValue::Text(String::new()), ports);
            }
        }
        Ok(())
    }

    /// A setting that is not one of the display panel (the time zone).
    pub fn take(&mut self, key: &str, value: &SettingValue) {
        if key == night::ZONE {
            self.night.take(key, value);
        }
    }

    /// The compositor is gone, and with it what it was told.
    pub fn compositor_gone(&mut self) {
        self.told.clear();
        self.next = None;
    }

    /// When [`Pictures::settle`] has to run again (ms on the service's clock).
    pub fn next_deadline(&self) -> Option<u64> {
        self.next
    }

    /// Tells the compositor what is new since the last time. `ms` is the service's clock, `unix`
    /// the time of day (seconds since 1970).
    pub fn settle(&mut self, core: &mut Core, ms: u64, unix: i64, ports: &Ports<'_>) {
        for (key, value) in core.raw_from(night::PREFIX) {
            self.night.take(key, value);
        }
        let connected = core.connected().to_vec();
        self.told
            .retain(|id, _| connected.iter().any(|c| c.details.id == *id));
        let (kelvin, wait) = self.night.at(unix);
        let wait = wait.filter(|_| !connected.is_empty());
        self.next = wait.map(|s| ms + s.min(LOOK_S) * 1000);
        for c in &connected {
            self.brightness(core, c, ports);
            self.colours(core, c, kelvin, ports);
        }
    }

    fn brightness(&mut self, core: &mut Core, c: &Connected, ports: &Ports<'_>) {
        let key = format!("display.{}.brightness", c.id);
        let Some(now) = c.details.picture.brightness else {
            return;
        };
        let now = (i64::from(now) + 5) / 10;
        let told = &mut self.told.entry(c.details.id).or_default().percent;
        if told.is_none() && core.untouched(&key) {
            if core.put(&key, SettingValue::Integer(now), ports) {
                *told = Some(now);
            }
            return;
        }
        let Some(SettingValue::Integer(want)) = core.raw(&key) else {
            return;
        };
        let want = (*want).clamp(0, 100);
        let request = Request::ConfigureBrightness {
            output: c.details.id,
            permille: want as u16 * 10,
        };
        if told.unwrap_or(now) == want || ports.compositor.send(request) {
            *told = Some(want);
        }
    }

    fn colours(&mut self, core: &Core, c: &Connected, kelvin: u16, ports: &Ports<'_>) {
        // (switched off, every display shows pictures as they are; the night light stays)
        let managed = core.raw(MANAGEMENT) != Some(&SettingValue::Flag(false));
        let profile = match managed {
            true => text(core.raw(&profile_key(c))),
            false => "",
        };
        let shows = match profile {
            "" => None,
            PROFILE_OWN => own_colours(&c.details),
            id => self.store.get(id).cloned(),
        };
        let want = Colours {
            profile: shows.as_ref().map_or("", |_| profile).to_owned(),
            kelvin,
        };
        let plain = want.profile.is_empty() && kelvin == DAYLIGHT;
        let told = &mut self.told.entry(c.details.id).or_default().colours;
        if told.as_ref() == Some(&want) {
            return;
        }
        let map = match plain {
            true => None,
            false => shows.unwrap_or_else(Shows::srgb).map(warmth(kelvin)),
        };
        let output = c.details.id;
        if ports
            .compositor
            .send(Request::ConfigureColour { output, map })
        {
            *told = Some(want);
        }
    }
}

fn profile_key(c: &Connected) -> String {
    format!("display.{}.color_profile", c.id)
}

fn text(value: Option<&SettingValue>) -> &str {
    match value {
        Some(SettingValue::Text(t)) => t,
        _ => "",
    }
}
