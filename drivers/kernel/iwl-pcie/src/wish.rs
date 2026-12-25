//! What the host wishes of the card beside connecting (OFFEN-PLAN 4.3e): to save power while
//! nothing happens, and to keep to the rules of the country the firmware names. Both are off until
//! somebody asks: then the card stays awake, probes where no radar may be, and opens a network of
//! its own only on the channels that are free everywhere.

use crate::dev::{Event, Wlan};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::ht::HtPeer;
use ultar_iwl::regulatory::{self, Rules};
use ultar_iwl::vht::VhtPeer;
use ultar_iwl::{cmd, power, rx};

/// The wishes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    /// The station dozes between the beacons.
    pub save_power: bool,
    /// Search, width and networks of its own follow the rules of the country.
    pub country: bool,
}

impl Wish {
    /// In one byte.
    pub fn bits(self) -> u8 {
        self.save_power as u8 | (self.country as u8) << 1
    }

    /// Out of one byte; `None`: it holds a wish nobody knows.
    pub fn from_bits(b: u8) -> Option<Wish> {
        (b < 4).then_some(Wish { save_power: b & 1 != 0, country: b & 2 != 0 })
    }
}

/// The wish, and what the firmware said of the country.
#[derive(Default)]
pub struct Local {
    pub wish: Wish,
    rules: Option<Rules>,
    /// The answer as it came: none of a real card has been recorded yet.
    answer: Vec<u8>,
}

impl Local {
    /// After a restart of the firmware: the wish stays, the country is asked for again.
    pub fn again(wish: Wish) -> Local {
        Local { wish, ..Local::default() }
    }
}

/// The channels as text, neighbours joined: `1-13 36-48`.
fn ranges(channels: &[u8]) -> String {
    let mut parts: Vec<(u8, u8)> = Vec::new();
    for &c in channels {
        let step = if c <= 14 { 1 } else { 4 };
        match parts.last_mut().filter(|p| p.1.checked_add(step) == Some(c)) {
            Some(p) => p.1 = c,
            None => parts.push((c, c)),
        }
    }
    let one = |&(a, b): &(u8, u8)| if a == b { format!("{a}") } else { format!("{a}-{b}") };
    parts.iter().map(one).collect::<Vec<_>>().join(" ")
}

impl Wlan {
    /// The host's wishes; what changes takes effect at once.
    pub fn wish(&mut self, wish: Wish) -> Result<(), String> {
        let old = core::mem::replace(&mut self.local.wish, wish);
        if wish.save_power != old.save_power && self.ap.as_ref().is_some_and(|a| a.authorized) {
            self.power(wish.save_power);
        }
        if wish.country && !old.country {
            self.ask_country(regulatory::WHATEVER, regulatory::ASK)?;
        }
        Ok(())
    }

    /// Asks the firmware for the rules of a country, or for the one it is in.
    pub fn ask_country(&mut self, country: [u8; 2], source: u8) -> Result<(), String> {
        self.local.answer = self.send(cmd::MCC_UPDATE, &regulatory::ask(country, source))?;
        self.local.rules = Rules::parse(&self.local.answer);
        let s = match &self.local.rules {
            Some(r) => format!("country {} (source {}), {} channels", name(r.country), r.source, r.channels.len()),
            None => format!("country: no rules in an answer of {} bytes", self.local.answer.len()),
        };
        self.note(&s);
        Ok(())
    }

    /// The firmware reports another country: the rules are asked for again. As Linux does it, a
    /// station keeps the ones it connected under while only other access points say otherwise. A
    /// network of one's own on a channel that is no longer free ends.
    pub fn country_changed(&mut self, p: &rx::Packet<'_>) -> bool {
        if !p.is(regulatory::CHANGED) {
            return false;
        }
        let heard = regulatory::changed(p.payload).filter(|_| self.local.wish.country);
        let bound = self.ap.as_ref().is_some_and(|a| a.associated);
        let Some((country, source)) = heard.filter(|h| h.1 != regulatory::FROM_AIR || !bound) else { return true };
        if let Err(e) = self.ask_country(country, source) {
            self.note(&format!("country: {e}"));
        }
        let lost = |c: u8| self.rules().is_some_and(|r| !r.may_start(c));
        if self.hosting.channel().is_some_and(lost) {
            self.note("the country does not allow this network here");
            self.host_stop();
            self.events.push_back(Event::Disconnected { reason: 3, by_ap: false });
        }
        true
    }

    /// The rules to keep to, narrowed by what the access points around say. `None`: nobody asks
    /// for them, or the firmware did not tell any.
    pub fn rules(&self) -> Option<Rules> {
        let rules = self.local.rules.as_ref().filter(|_| self.local.wish.country)?;
        Some(rules.clone().narrowed(&self.seen.list))
    }

    /// What of the access point's width the country allows on the way to it.
    pub fn as_allowed(&self, channel: u8, ht: Option<HtPeer>, vht: Option<VhtPeer>) -> (Option<HtPeer>, Option<VhtPeer>) {
        let Some(r) = self.rules() else { return (ht, vht) };
        let ht = ht.map(|h| if r.wide(channel, h.secondary) { h } else { HtPeer { secondary: 0, ..h } });
        let vht = vht.map(|v| if r.wider(v.centre) { v } else { VhtPeer { centre: 0, ..v } });
        (ht, vht)
    }

    /// Awake, or dozing between the beacons 100 ms after the last frame. As delivered the station
    /// is awake (as Linux without power saving): the access point keeps no frames back for it,
    /// incoming connections and broadcasts (ARP) arrive at once. With it goes how often it gives
    /// a sign of life, after the access point's beacons. If the firmware refuses, the connection
    /// stays.
    pub fn power(&mut self, saving: bool) {
        let Some(bss) = self.ap.as_ref().map(|a| &a.bss) else { return };
        let keep_alive = power::keep_alive_s(bss.beacon_interval, bss.dtim_period());
        let version = match crate::fw::MAC_POWER_VERSION.load(core::sync::atomic::Ordering::Relaxed) {
            0 => None,
            v => Some(v),
        };
        let state = if saving { "saving" } else { "always awake" };
        let s = match self.send(power::MAC_POWER, &power::mac_power(saving, keep_alive, version)) {
            Ok(_) => format!("power: {state}, keep-alive {keep_alive} s"),
            Err(e) => format!("power: command refused ({e})"),
        };
        self.note(&s);
    }

    /// The lines for `/sys/kernel/ultar/wlan`: nothing while there is no wish.
    pub fn wish_text(&self) -> String {
        let mut t = String::new();
        if self.local.wish.save_power {
            t += "power saving wished\n";
        }
        if !self.local.wish.country {
            return t;
        }
        match self.rules() {
            Some(r) => {
                let all: Vec<u8> = r.channels.iter().map(|c| c.number).collect();
                let own: Vec<u8> = all.iter().copied().filter(|&c| r.may_start(c)).collect();
                t += &format!("country {} (source {}) channels {} own network {}\n", name(r.country), r.source, ranges(&all), ranges(&own));
            }
            None => t += "country unknown: channels that are free everywhere\n",
        }
        let raw: String = self.local.answer.iter().map(|b| format!("{b:02x}")).collect();
        t + &format!("country answer {raw}\n")
    }
}

fn name(country: [u8; 2]) -> String {
    country.iter().map(|&b| b as char).collect()
}

/// Sets the wishes of the card in use.
pub fn wish(wish: Wish) -> Result<(), String> {
    crate::dev::with(|w| w.wish(wish)).unwrap_or_else(|| Err(String::from("no wifi")))
}

/// The rules it keeps to ([`Wlan::rules`]).
pub fn rules() -> Option<Rules> {
    crate::dev::with(|w| w.rules()).flatten()
}

#[cfg(test)]
mod tests;
