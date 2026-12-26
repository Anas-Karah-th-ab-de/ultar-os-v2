//! What the services say once, at the start of the shell: apps, notifications, settings, the
//! phone's panel, mobile data, the torch, the next appointment. The shell and the services start together:
//! a service that is not on the bus yet is asked again until it is there. Before, the home screen
//! kept the built-in list of apps and the quick settings had no torch until the next start.

use super::{apps_from, note_from, Link, CALL, DND, LOCATION, NIGHT, POWER_MODE, ZONE};
use crate::model::quick::Toggle;
use crate::model::Mobile;
use std::time::{Duration, Instant};
use ultar_bus::messages::{launcher, modem, notify, power, settings};
use ultar_bus::{BusError, Call, ErrorCode};
use ultar_i18n::Translator;
use ultar_surface::proto::OutputInfo;

/// How long until a missing service is asked again; twice as long each time …
const FIRST_PAUSE: Duration = Duration::from_secs(1);
/// … up to this (a phone without a radio never gets the service of the radio).
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// What one service says at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Apps,
    Notes,
    Settings,
    Display,
    Data,
    Torch,
    Next,
}

/// The service is not on the bus (yet).
struct Missing;

/// Nobody offers the called service now: it is not on the bus (yet), or rests after crashes.
pub(super) fn nobody_there(error: &BusError) -> bool {
    let BusError::Remote(code) = error else {
        return false;
    };
    matches!(code, ErrorCode::UnknownService | ErrorCode::ServiceDown)
}

/// What is still to be asked.
#[derive(Debug, Default)]
pub(super) struct Start {
    missing: Vec<Part>,
    /// When, and the pause after that.
    again: Option<(Instant, Duration)>,
    displays: Vec<settings::DisplayDescriptor>,
}

impl Link {
    /// Asks for everything; `outputs`: the phone's panel, for the settings service.
    pub fn load(&mut self, m: &mut Mobile, tr: &Translator, outputs: &[OutputInfo]) {
        self.start.displays = outputs.iter().map(panel).collect();
        // the settings first: they say the zone the times are written in
        self.start.missing = vec![
            Part::Settings,
            Part::Apps,
            Part::Notes,
            Part::Data,
            Part::Torch,
            Part::Next,
            Part::Display,
        ];
        self.ask_missing(m, tr, FIRST_PAUSE);
    }

    /// Notifications and the next appointment are written when they arrive: they are asked for
    /// once more when the language, the zone or the way the person reads times is another one.
    pub fn write_again(&mut self) {
        for part in [Part::Notes, Part::Next] {
            if !self.start.missing.contains(&part) {
                self.start.missing.push(part);
            }
        }
        self.start.again = Some((Instant::now(), FIRST_PAUSE));
    }

    /// Asks the services that were not there, when it is time; `true` when one answered.
    pub(super) fn ask_again(&mut self, m: &mut Mobile, tr: &Translator) -> bool {
        match self.start.again {
            Some((at, pause)) if Instant::now() >= at => self.ask_missing(m, tr, pause),
            _ => false,
        }
    }

    fn ask_missing(&mut self, m: &mut Mobile, tr: &Translator, pause: Duration) -> bool {
        let parts = std::mem::take(&mut self.start.missing);
        let asked = parts.len();
        for part in parts {
            if self.ask_part(part, m, tr).is_err() {
                self.start.missing.push(part);
            }
        }
        let remaining = !self.start.missing.is_empty();
        let next = (Instant::now() + pause, (pause * 2).min(LONGEST_PAUSE));
        self.start.again = remaining.then_some(next);
        self.start.missing.len() < asked
    }

    /// The answer to `call`: `Err` only when nobody offers the service now, `None` when it could
    /// not answer (it is not asked again: a call to it may take its whole time).
    fn said<C: Call>(&self, call: &C) -> Result<Option<C::Reply>, Missing> {
        match self.client.call(call, CALL) {
            Err(error) if nobody_there(&error) => Err(Missing),
            other => Ok(other.ok()),
        }
    }

    fn ask_part(&mut self, part: Part, m: &mut Mobile, tr: &Translator) -> Result<(), Missing> {
        match part {
            Part::Apps => {
                let reply = self.said(&launcher::List {})?;
                let apps = reply.into_iter().flat_map(|r| r.apps);
                let listed: Vec<String> = apps.map(|a| a.app).collect();
                if !listed.is_empty() {
                    m.launcher.apps = apps_from(&listed);
                }
            }
            Part::Notes => {
                if let Some(r) = self.said(&notify::List {})? {
                    let off = super::super::zone_offset(&self.zone);
                    let notes = r.notes.iter().rev();
                    m.notes = notes.map(|p| note_from(p, tr, off)).collect();
                }
            }
            Part::Settings => self.ask_settings(m)?,
            Part::Display => self.report_display(m)?,
            Part::Data => {
                if let Some(d) = self.said(&modem::ModemSetData { on: None })? {
                    m.quick.set(Toggle::MobileData, d.on);
                }
            }
            Part::Torch => {
                if let Some(t) = self.said(&power::Torch { on: None })? {
                    m.hardware.torch = t.present;
                    m.quick.set(Toggle::Torch, t.on);
                }
            }
            Part::Next => {
                if self.load_next(m, tr) {
                    return Err(Missing);
                }
            }
        }
        Ok(())
    }

    fn ask_settings(&mut self, m: &mut Mobile) -> Result<(), Missing> {
        let get = settings::Get { key: DND.into() };
        let first = self.said(&get)?.and_then(|r| r.value);
        for (value, t) in [
            (first, Toggle::Dnd),
            (self.get(NIGHT), Toggle::NightLight),
            (self.get(LOCATION), Toggle::Location),
        ] {
            if let Some(settings::SettingValue::Flag(on)) = value {
                m.quick.set(t, on);
            }
        }
        for key in crate::model::helper::KEYS {
            if let Some(value) = self.get(key) {
                m.status.helper.setting(key, &value);
            }
        }
        if let Some(settings::SettingValue::Text(zone)) = self.get(ZONE) {
            self.zone = zone;
        }
        self.look.read(&self.client);
        if let Some(settings::SettingValue::Text(mode)) = self.get(POWER_MODE) {
            m.quick.set(Toggle::Saver, mode == "saver");
        }
        Ok(())
    }

    /// Tells the settings service the phone's panel and reads its brightness.
    fn report_display(&mut self, m: &mut Mobile) -> Result<(), Missing> {
        let displays = self.start.displays.clone();
        let Some(r) = self.said(&settings::SetDisplays { displays })? else {
            return Ok(());
        };
        self.brightness = r.ids.first().map(|id| format!("display.{id}.brightness"));
        m.hardware.brightness = self.brightness.is_some();
        if let Some(key) = self.brightness.clone() {
            if let Some(settings::SettingValue::Integer(v)) = self.get(&key) {
                m.quick.brightness = v.clamp(0, 100) as u8;
            }
        }
        Ok(())
    }
}

fn panel(o: &OutputInfo) -> settings::DisplayDescriptor {
    settings::DisplayDescriptor {
        connector: o.name.to_ascii_lowercase(),
        internal: true,
        width_px: o.width,
        height_px: o.height,
        refresh_mhz: o.refresh_millihertz,
        ..settings::DisplayDescriptor::default()
    }
}
