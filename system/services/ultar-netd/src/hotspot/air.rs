//! The guests behind a Wi-Fi card: it becomes an access point ([`crate::wifi::host`]), and from
//! then on it is like a cable with nobody else at it.
//!
//! The card is shared and has its address before its network begins: nobody who comes in is ever
//! more than a guest, and this device never asks one of them for an address.
//!
//! Off unless the setting [`KEY`] says so: no access point of this driver has been in the air of a
//! real card yet.

use super::{leave, share_of, subnet, Scene, Sharing, Stage};
use crate::wifi::host::{NoHost, Plan};
use crate::wifi::Hosting;
use std::net::Ipv4Addr;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::HotspotProblem;
use ultar_bus::messages::settings::SettingValue;
use ultar_hal_linux::net::{Interface, Share};

/// The setting: Wi-Fi cards may be access points.
pub const KEY: &str = "developer.wifi_hotspot";

/// Who puts the network in the air.
pub trait Radio {
    /// The person's switch.
    fn on(&self) -> bool;
    /// The network of `plan` from now on; `None`: none any more. What becomes of it comes back with
    /// `number`.
    fn host(&self, number: u64, plan: Option<Plan>);
}

/// The network in the air.
#[derive(Default)]
pub(super) struct InTheAir {
    /// What [`KEY`] says (`None`: not heard yet).
    may: Option<bool>,
    /// The last order, and its number.
    ordered: Option<Plan>,
    number: u64,
    /// What came of it.
    heard: Option<Hosting>,
}

impl InTheAir {
    /// Whether Wi-Fi cards may be access points.
    pub(super) fn may(&self) -> bool {
        self.may == Some(true)
    }

    /// The name of the network in the air.
    pub(super) fn name(&self) -> Option<String> {
        let on = matches!(self.state(), Some(Ok(_)));
        self.ordered.as_ref().filter(|_| on).map(|p| p.ssid.clone())
    }

    /// Whether the device `mac` is in it (one that left keeps its address for a while).
    pub(super) fn inside(&self, mac: [u8; 6]) -> bool {
        let on = matches!(self.state(), Some(Ok(_)));
        !on || self.heard.as_ref().is_some_and(|h| h.guests.contains(&mac))
    }

    fn state(&self) -> Option<Result<u8, NoHost>> {
        let h = self.heard.as_ref()?;
        (h.order == self.number).then_some(h.channel)
    }

    /// The order counts no more: what was wrong is tried again.
    pub(super) fn anew(&mut self) {
        if matches!(self.state(), Some(Err(_))) {
            self.ordered = None;
        }
    }
}

/// The address the card has already, when it is one for guests and no network around has it.
fn kept(card: &Interface, s: &Scene<'_>) -> Option<Ipv4Addr> {
    let mine = match share_of(card) {
        Share::No => None,
        _ => card
            .ipv4
            .as_ref()
            .and_then(|v| v.address.as_deref())
            .and_then(subnet::parse),
    };
    let around = s.around(&card.name);
    let clash = |a| {
        around
            .iter()
            .any(|t| subnet::clash(*t, (a, subnet::PREFIX)))
    };
    mine.map(|m| m.0)
        .filter(|a| subnet::ours(*a) && !clash(*a))
}

/// The network's name when the person gave none: this device's, told apart by its card.
fn name(card: &Interface) -> String {
    let end = card.mac.as_deref().unwrap_or_default().replace(':', "");
    let end = end
        .get(end.len().saturating_sub(4)..)
        .unwrap_or_default()
        .to_uppercase();
    format!("Ultar {end}").trim_end().to_owned()
}

impl Sharing {
    /// A setting changed, or was read at the start; whether it is about this.
    pub fn on_setting(&mut self, key: &str, value: &SettingValue) -> bool {
        match (key, value) {
            (KEY, SettingValue::Flag(on)) => self.air.may = Some(*on),
            _ => return false,
        }
        true
    }

    /// Whether the settings service has said what is wanted.
    pub fn known(&self) -> bool {
        self.air.may.is_some()
    }

    /// What became of an order.
    pub fn heard(&mut self, state: Option<Hosting>) {
        self.air.heard = state;
    }

    /// No network in the air (any more).
    pub(super) fn silence(&mut self, s: &Scene<'_>) {
        let running = !matches!(self.air.state(), Some(Err(_)));
        if self.air.ordered.take().is_some() && running {
            self.air.number += 1;
            s.radio.host(self.air.number, None);
        }
    }

    /// The network the settings ask for.
    fn plan(&self, card: &Interface, password: Secret) -> Plan {
        let settings = &self.kept.settings;
        let named = Some(settings.ssid.clone()).filter(|n| !n.is_empty());
        Plan {
            interface: card.name.clone(),
            ssid: named.unwrap_or_else(|| name(card)),
            password,
            band: settings.band,
        }
    }

    /// The next stage with a Wi-Fi card.
    pub(super) fn wireless(&mut self, card: &Interface, before: Stage, s: &Scene<'_>) -> Stage {
        let wait = |problem| {
            leave(s, None);
            Stage::Waiting(problem)
        };
        if !self.air.may() {
            self.silence(s);
            return wait(HotspotProblem::NoAccessPoint);
        }
        if !s.radio.on() {
            self.silence(s);
            return wait(HotspotProblem::RadioOff);
        }
        let Some(password) = self.password() else {
            return wait(HotspotProblem::Refused);
        };
        let plan = self.plan(card, password);
        let same = self.air.ordered.as_ref() == Some(&plan);
        match self.air.state().filter(|_| same) {
            Some(Err(NoHost::Unable | NoHost::NoChannel)) => {
                return wait(HotspotProblem::NoAccessPoint)
            }
            Some(Err(NoHost::Refused)) => return wait(HotspotProblem::Refused),
            // (the card was busy, or started again: once more)
            Some(Err(NoHost::Busy | NoHost::Ended)) => self.air.ordered = None,
            _ => {}
        }
        let Some(address) = kept(card, s).or_else(|| self.settle(card, s)) else {
            return Stage::Waiting(HotspotProblem::Refused);
        };
        if self.air.ordered.as_ref() != Some(&plan) {
            self.air.number += 1;
            s.radio.host(self.air.number, Some(plan.clone()));
            self.air.ordered = Some(plan);
        }
        if !matches!(self.air.state(), Some(Ok(_))) || !card.up {
            return Stage::Airing(card.name.clone());
        }
        match before {
            Stage::On(r) if r.card == card.name && r.address == address => self.go_on(r, card, s),
            _ => self.open(card, address, s),
        }
    }
}
