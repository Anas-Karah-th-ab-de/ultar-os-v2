//! The built-in panel of a laptop (OFFEN-PLAN 4.12; what the registers are told: `ultar_intel_display::panel`): its
//! power around its picture, and its light.
//!
//! Behind the word `licht` (`\ultar\intel-display-mehr`, or `+licht` at run time: `guard::choose`) – no machine has
//! proven it yet. Without the word the panel stays as the firmware lit it: its picture is never switched off
//! ([`Device::keeps`]), because nobody could switch it on again, and its brightness is not offered.

use super::device::{Device, Output};
use super::guard;
use spin::Mutex;
use ultar_intel_display::optin::More;
use ultar_intel_display::panel::{Light, Power};
use ultar_intel_display::Error;

/// The panel's two halves, and the brightness it comes back with.
#[derive(Clone, Copy)]
struct Panel {
    /// None on a display generation whose pictures the driver only takes over: its panel stays on.
    power: Option<Power>,
    light: Light,
    level: u32,
}

/// Taken over once, when it is needed first; a laptop has one.
static PANEL: Mutex<Option<Panel>> = Mutex::new(None);

/// Steps of the brightness programs see.
pub const STEPS: u16 = 1000;

/// The clock the light output counts (kHz): Meteor Lake's south display engine, and the ones before.
fn raw_khz(ver: u8) -> u32 {
    if ver >= 14 { 38_400 } else { 24_000 }
}

impl Device {
    pub(super) fn is_panel(&self, port: u8) -> bool {
        self.outputs.iter().any(|o| o.port == port && o.panel)
    }

    /// The driver leaves the picture on `port` alone: a built-in panel without the word `licht`.
    pub(super) fn keeps(&self, port: u8) -> bool {
        self.is_panel(port) && !guard::more().has(More::LIGHT)
    }

    /// The panel on `port`, taken over from the firmware when it is needed first.
    fn panel(&mut self, port: u8) -> Option<Panel> {
        if !self.is_panel(port) || self.keeps(port) {
            return None;
        }
        let mut known = PANEL.lock();
        if known.is_none() {
            let ver = self.plat.display_ver;
            let (sequencer, output) = (Power::find(&mut self.mmio), Light::find(&mut self.mmio));
            let power = self.plat.can_modeset().then(|| Power::take(&mut self.mmio, sequencer, ver));
            let light = Light::take(&mut self.mmio, output, raw_khz(ver));
            let (level, most) = light.value(&mut self.mmio);
            let times = power.map(|p| p.delays());
            crate::kprintln!("[intel-display] built-in panel on port {port}: sequencer {sequencer}, light {output} at {level} of {most}, {times:?}");
            *known = Some(Panel { power, light, level: if level == 0 { most } else { level } });
        }
        *known
    }

    /// The sequencer of the panel on `port`.
    fn power_of(&mut self, port: u8) -> Option<Power> {
        self.panel(port)?.power
    }

    /// Before the AUX channel of `o` is used: a panel that is off answers once it has the supply of that channel.
    pub(super) fn panel_answers(&mut self, o: Output) {
        if let Some(Err(e)) = self.power_of(o.port).map(|p| p.aux_on(&mut self.mmio)) {
            crate::kprintln!("[intel-display] built-in panel: no AUX supply: {e}");
        }
    }

    /// Before a mode set on `port`: the panel has its power, and nobody sees the change.
    pub(super) fn panel_before(&mut self, port: u8) -> Result<(), Error> {
        let Some(p) = self.power_of(port) else { return Ok(()) };
        if p.is_on(&mut self.mmio) {
            p.let_light(&mut self.mmio, false);
            return Ok(());
        }
        p.on(&mut self.mmio)
    }

    /// The picture on `port` runs: the light goes on, as bright as it was.
    pub(super) fn panel_lit(&mut self, port: u8) {
        let Some(Panel { power: Some(power), light, level }) = self.panel(port) else { return };
        light.on(&mut self.mmio, level);
        power.let_light(&mut self.mmio, true);
    }

    /// The picture on `port` is about to end: the light first.
    pub(super) fn panel_dark(&mut self, port: u8) {
        let Some(Panel { power: Some(power), light, .. }) = self.panel(port) else { return };
        power.let_light(&mut self.mmio, false);
        light.off(&mut self.mmio);
    }

    /// The picture on `port` ended: the panel's power goes.
    pub(super) fn panel_off(&mut self, port: u8) {
        if let Some(Err(e)) = self.power_of(port).map(|p| p.off(&mut self.mmio)) {
            crate::kprintln!("[intel-display] built-in panel: still has power: {e}");
        }
    }

    /// Its brightness, of [`STEPS`].
    pub(super) fn panel_value(&mut self, port: u8) -> Option<u16> {
        let p = self.panel(port)?;
        let (now, most) = p.light.value(&mut self.mmio);
        Some((u64::from(now) * u64::from(STEPS) / u64::from(most)) as u16)
    }

    /// Sets its brightness, of [`STEPS`]; remembered for the next time it is lit.
    pub(super) fn panel_set(&mut self, port: u8, value: u16) {
        let Some(p) = self.panel(port) else { return };
        let (_, most) = p.light.value(&mut self.mmio);
        let level = (u64::from(most) * u64::from(value.min(STEPS)) / u64::from(STEPS)) as u32;
        p.light.set(&mut self.mmio, level);
        if let Some(k) = PANEL.lock().as_mut() {
            k.level = level.max(p.light.least());
        }
    }
}

/// The driver leaves the device: the next one looks at the registers again.
pub(super) fn forget() {
    *PANEL.lock() = None;
}
