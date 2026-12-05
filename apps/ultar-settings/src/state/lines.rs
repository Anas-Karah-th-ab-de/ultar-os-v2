//! What the Network, Sound and list-of-areas pages read beside the services' main states:
//! energy, the mobile line, the address on trial; the sound devices and the apps that play.

use ultar_bus::messages::audio::{AppVolume, Output};
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::net::Ipv4Trial;
use ultar_bus::messages::power::PowerState;

/// One-line states and what waits for the person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    /// `power.state` (the list of areas).
    pub power: Option<PowerState>,
    /// `modem.summary` (the list of areas; `None`: no such topic).
    pub modem: Option<ModemSummary>,
    /// `net.ipv4_trial`: the interface whose address waits for "keep" (Network page).
    pub trial: Option<Ipv4Trial>,
}

impl Lines {
    /// The interface whose address waits for "keep", if any.
    pub fn trial_of(&self) -> Option<&str> {
        self.trial.as_ref()?.interface.as_deref()
    }
}

/// The Sound page's lists (`None` each: not read, or the service does not list it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundView {
    /// `audio.outputs`.
    pub outputs: Option<Vec<Output>>,
    /// `audio.inputs`.
    pub inputs: Option<Vec<Output>>,
    /// `audio.app_streams`: the apps that play now, with their volume.
    pub apps: Option<Vec<AppVolume>>,
}
