//! What the Network, Sound and list-of-areas pages read beside the services' main states:
//! energy, the mobile line, the address on trial; the sound devices and the apps that play.

use std::time::Instant;
use ultar_bus::messages::audio::{AppVolume, InputsReply, Output, RoutesReply};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::net::{Hotspot, Ipv4Trial, Ipv6State};
use ultar_bus::messages::power::PowerState;
use ultar_bus::messages::reader::ReaderState;
use ultar_ui::ui::Rows;

/// One-line states and what waits for the person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    /// `power.state` (the list of areas).
    pub power: Option<PowerState>,
    /// `modem.summary` (the list of areas; `None`: no such topic).
    pub modem: Option<ModemSummary>,
    /// `net.ipv4_trial`: the interface whose address waits for "keep" (Network page).
    pub trial: Option<Ipv4Trial>,
    /// `net.ipv6` (Network page; `None`: the service does not tell it).
    pub ipv6: Option<Ipv6State>,
    /// `net.hotspot` (Network page; `None`: the service does not tell it).
    pub hotspot: Option<Hotspot>,
    /// `net.hotspot_password`, while the person looks at it.
    pub hotspot_password: Option<Secret>,
    /// `reader.state` (Accessibility page; `None`: no screen reader on this device).
    pub reader: Option<ReaderState>,
    /// The rules per network and app, the sign-in, the VPN and sharing the internet.
    pub more: super::net::NetMore,
    /// The rows with "Forget": the saved networks, or the paired devices.
    pub forget: Rows,
}

impl Lines {
    /// The interface whose address waits for "keep", if any.
    pub fn trial_of(&self) -> Option<&str> {
        self.trial.as_ref()?.interface.as_deref()
    }

    /// Whether a click on "Forget" was made for the row `id`: it has not just moved up there.
    pub fn may_forget(&self, id: &str) -> bool {
        self.forget.stand(id, Instant::now())
    }
}

/// The Sound page's lists (`None` each: not read, or the service does not list it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundView {
    /// `audio.outputs`.
    pub outputs: Option<Vec<Output>>,
    /// Nobody chose the one in use.
    pub output_automatic: bool,
    /// `audio.inputs`.
    pub inputs: Option<InputsReply>,
    /// `audio.app_streams`: the apps that play now, with their volume.
    pub apps: Option<Vec<AppVolume>>,
    /// `audio.routes`: the devices of calls and the outputs of apps.
    pub routes: Option<RoutesReply>,
}
