//! Sharing this device's internet (OFFEN-PLAN 8.1, `docs/archiv/integration/netz-ton-mehrfach.md` N7): the
//! devices behind one of its cards get an address ([`desk`]), names ([`crate::names`]) and the way
//! out, which the kernel makes theirs (`teilen` in `ultar_ipv4`, `kernel: weiter.rs`).
//!
//! **No second router.** A device that gives out addresses in a network that has a router already
//! takes the others there off the network. So before a cable is shared the kernel asks for an
//! address at it like any device: who answers is the router, and the cable stays as it is
//! ([`HotspotProblem::OtherRouter`]). After [`ASK`] without an answer nobody else is there. A cable
//! that was pulled may come back somewhere else: it is asked anew.
//!
//! **What stays.** How it is to be is kept (0600: the password is among it), that it is on is not:
//! a device that was switched off shares nothing by itself unless the person said so. Only a
//! service that started anew goes on where the kernel still shares.

pub mod air;
pub mod desk;
pub mod subnet;

use crate::names::{NameService, Plan, Upstream};
use desk::{Desk, News, Place};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    Hotspot, HotspotCard, HotspotGuest, HotspotPhase, HotspotProblem, HotspotSettings, NetOutcome,
    SetHotspot,
};
use ultar_hal::HalError;
use ultar_hal_linux::net::{Interface, Interfaces, Ipv4Request, Ipv4State, Share, StaticIpv4};
use ultar_svckit::store;

/// How long a router at the cable has to give this device an address.
pub const ASK: Duration = Duration::from_secs(8);
/// The file below the state directory.
const KEPT: &str = "hotspot";
/// What the guests need of this device: addresses, names (also those too long for a datagram).
const PORTS: [(&str, u16); 3] = [("udp", 67), ("udp", 53), ("tcp", 53)];

/// What is kept.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
struct Kept {
    settings: HotspotSettings,
    password: Option<Secret>,
    /// This device's address among the guests, the last time.
    address: Option<String>,
}

/// What the guests ask of this device.
pub struct Desks {
    /// Addresses.
    pub addresses: Desk,
    /// Names.
    pub names: NameService,
}

/// Opens the desks at this device's address among the guests.
pub type Opens = Box<dyn Fn(Ipv4Addr, News) -> std::io::Result<Desks> + Send>;

fn open(address: Ipv4Addr, news: News) -> std::io::Result<Desks> {
    Ok(Desks {
        addresses: Desk::open(Place::of(address), news)?,
        names: NameService::for_guests((address, 53).into()),
    })
}

struct Running {
    card: String,
    address: Ipv4Addr,
    desks: Desks,
}

enum Stage {
    Off,
    /// Whether somebody gives out addresses at this cable already.
    Asking(String, Instant),
    /// The network of this Wi-Fi card is on its way into the air.
    Airing(String),
    On(Running),
    Waiting(HotspotProblem),
}

/// What this needs of the kernel.
pub trait Cards {
    /// The IPv4 configuration of a card.
    fn give(&self, card: &str, request: &Ipv4Request) -> Result<(), HalError>;
    /// Whether the devices behind it are guests.
    fn share(&self, card: &str, share: Share) -> Result<(), HalError>;
    /// The VPN's interface, which is none of the list.
    fn tunnel(&self) -> Option<Ipv4State>;
}

impl Cards for Interfaces {
    fn give(&self, card: &str, request: &Ipv4Request) -> Result<(), HalError> {
        self.set_ipv4(card, request)
    }

    fn share(&self, card: &str, share: Share) -> Result<(), HalError> {
        self.set_share(card, share)
    }

    fn tunnel(&self) -> Option<Ipv4State> {
        self.ipv4(crate::guard::TUNNEL)
    }
}

/// The network around this device as it is now.
pub struct Scene<'a> {
    /// The kernel.
    pub kernel: &'a dyn Cards,
    /// Who makes a Wi-Fi card an access point.
    pub radio: &'a dyn air::Radio,
    /// The list.
    pub list: &'a [Interface],
    /// The one that carries the internet.
    pub internet: Option<&'a str>,
    /// Where the guests' names are asked.
    pub names: Upstream,
    /// Now.
    pub now: Instant,
}

impl Scene<'_> {
    /// The networks this device is in beside the one behind `card`, the VPN's included.
    fn around(&self, card: &str) -> Vec<(Ipv4Addr, u8)> {
        let others = self
            .list
            .iter()
            .filter(|i| i.name != card)
            .filter_map(|i| i.ipv4.clone());
        let tunnel = self.kernel.tunnel();
        let address = |v: Ipv4State| subnet::parse(v.address.as_deref()?);
        others.chain(tunnel).filter_map(address).collect()
    }
}

/// The sharing.
pub struct Sharing {
    file: PathBuf,
    kept: Kept,
    /// `None`: before the first look at the kernel.
    wanted: Option<bool>,
    stage: Stage,
    air: air::InTheAir,
    opens: Opens,
    news: News,
    told: Option<Hotspot>,
}

fn printable(password: &str) -> bool {
    (8..=63).contains(&password.len()) && password.bytes().all(|b| (0x20..0x7f).contains(&b))
}

fn valid(s: &HotspotSettings) -> bool {
    s.ssid.len() <= 32 && !s.ssid.chars().any(char::is_control)
}

/// Twelve letters and digits nobody mixes up, in groups of four.
fn made_up() -> Option<Secret> {
    const LETTERS: &[u8; 31] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut text = String::new();
    while text.len() < 14 {
        let mut b = [0; 32];
        getrandom::getrandom(&mut b).ok()?;
        // (each as likely as the others: 8 times 31 of 256)
        for b in b.iter().filter(|b| **b < 248).take(14 - text.len()) {
            if matches!(text.len(), 4 | 9) {
                text.push('-');
            }
            text.push(char::from(LETTERS[usize::from(b % 31)]));
        }
        text.truncate(14);
    }
    Some(Secret::new(text))
}

impl Sharing {
    /// As it was kept below `state`.
    pub fn load(state: &Path) -> Sharing {
        let file = state.join(KEPT);
        Sharing {
            kept: store::load(&file).unwrap_or_default(),
            file,
            wanted: None,
            stage: Stage::Off,
            air: air::InTheAir::default(),
            opens: Box::new(open),
            news: Arc::new(|| {}),
            told: None,
        }
    }

    /// Who hears of a guest that came or went.
    pub fn tell(&mut self, news: News) {
        self.news = news;
    }

    /// The person's word (`net.set_hotspot`).
    pub fn set(&mut self, c: SetHotspot, list: &[Interface]) -> NetOutcome {
        let mut kept = self.kept.clone();
        if let Some(s) = c.settings {
            let card = |n: &String| list.iter().any(|i| i.name == *n);
            if s.interface.as_ref().is_some_and(|n| !card(n)) {
                return NetOutcome::NoDevice;
            }
            kept.settings = s;
        }
        kept.password = c.password.or(kept.password);
        let good = kept.password.as_ref().is_none_or(|p| printable(p.expose()));
        if !valid(&kept.settings) || !good || !self.keep(kept) {
            return NetOutcome::Failed;
        }
        self.wanted = Some(c.on);
        // (a problem from before is looked at anew)
        if matches!(self.stage, Stage::Waiting(_)) {
            self.stage = Stage::Off;
            self.air.anew();
        }
        NetOutcome::Done
    }

    fn keep(&mut self, kept: Kept) -> bool {
        if kept != self.kept && store::save(&self.file, &kept).is_err() {
            return false;
        }
        self.kept = kept;
        true
    }

    /// The Wi-Fi password; one is made up when there is none.
    pub fn password(&mut self) -> Option<Secret> {
        if self.kept.password.is_none() {
            let mut kept = self.kept.clone();
            kept.password = made_up();
            self.keep(kept);
        }
        self.kept.password.clone()
    }

    /// Whether interface `name` is this one's now: nobody else gives it an address.
    pub fn holds(&self, name: &str) -> bool {
        match &self.stage {
            Stage::Asking(card, _) | Stage::Airing(card) => card == name,
            Stage::On(r) => r.card == name,
            _ => false,
        }
    }

    /// The kernel's lines for the guests (`user`: whose sockets the desks are).
    pub fn lines(&self, user: u32) -> Vec<String> {
        let Stage::On(r) = &self.stage else {
            return Vec::new();
        };
        let line = |(proto, port): (&str, u16)| {
            format!("karte {} nimmt {proto} {port} nutzer {user}", r.card)
        };
        PORTS.map(line).into()
    }

    /// Goes on as far as it can now.
    pub fn step(&mut self, s: &Scene<'_>) {
        let shared = s.list.iter().any(|i| share_of(i) != Share::No);
        let wanted = *self
            .wanted
            .get_or_insert(self.kept.settings.at_start || shared);
        let card = self.card(s.list).filter(|_| wanted);
        self.stage = match card {
            Some(card) => self.with(card, s),
            None => {
                leave(s, None);
                self.silence(s);
                match wanted {
                    true => Stage::Waiting(HotspotProblem::NoCard),
                    false => Stage::Off,
                }
            }
        };
    }

    /// The card the person named; without a word the first Wi-Fi card, if it may be an access
    /// point.
    fn card<'a>(&self, list: &'a [Interface]) -> Option<&'a Interface> {
        match self.kept.settings.interface.as_deref() {
            Some(name) => list.iter().find(|i| i.name == name),
            None => list.iter().find(|i| i.wireless && self.air.may()),
        }
    }

    /// The next stage with `card`.
    fn with(&mut self, card: &Interface, s: &Scene<'_>) -> Stage {
        let before = std::mem::replace(&mut self.stage, Stage::Off);
        leave(s, Some(&card.name));
        let wait = |problem| {
            leave(s, None);
            Stage::Waiting(problem)
        };
        let Some(v) = card.ipv4.as_ref().filter(|v| v.share.is_some()) else {
            return wait(HotspotProblem::Refused);
        };
        if s.internet == Some(card.name.as_str()) {
            return wait(HotspotProblem::InUse);
        }
        if card.wireless {
            return self.wireless(card, before, s);
        }
        self.silence(s);
        if !card.up {
            return wait(HotspotProblem::NoCable);
        }
        if share_of(card) == Share::No {
            return self.ask(card, v, before, s);
        }
        let address = v.address.as_deref().and_then(subnet::parse).map(|a| a.0);
        let around = s.around(&card.name);
        let clash = |a: Ipv4Addr| {
            around
                .iter()
                .any(|t| subnet::clash(*t, (a, subnet::PREFIX)))
        };
        let free = |a: &Ipv4Addr| subnet::ours(*a) && !clash(*a);
        match (address.filter(free), before) {
            // another network of this device has these addresses now: the guests get new ones
            (None, _) => self.begin(card, s),
            (Some(a), Stage::On(r)) if r.card == card.name && r.address == a => {
                self.go_on(r, card, s)
            }
            // (the service started anew)
            (Some(a), _) => self.open(card, a, s),
        }
    }

    /// Whether somebody else is the router at this cable.
    fn ask(&mut self, card: &Interface, v: &Ipv4State, before: Stage, s: &Scene<'_>) -> Stage {
        if v.address.is_some() && !v.fixed {
            return Stage::Waiting(HotspotProblem::OtherRouter);
        }
        let since = match before {
            Stage::Asking(name, since) if name == card.name && !v.fixed => since,
            // asked from the beginning: at once, and three times more within the time (a fixed
            // address the person gave the card comes back when the sharing ends)
            _ => {
                return match s.kernel.give(&card.name, &Ipv4Request::Dhcp) {
                    Ok(()) => Stage::Asking(card.name.clone(), s.now),
                    Err(_) => Stage::Waiting(HotspotProblem::Refused),
                };
            }
        };
        // (an offer that is just being looked at is an answer, too)
        if v.state != "selecting" || s.now.saturating_duration_since(since) < ASK {
            return Stage::Asking(card.name.clone(), since);
        }
        self.begin(card, s)
    }

    fn share(&self) -> Share {
        match self.kept.settings.lan {
            true => Share::Lan,
            false => Share::Internet,
        }
    }

    /// The card gets its address among the guests, and they the way out.
    fn begin(&mut self, card: &Interface, s: &Scene<'_>) -> Stage {
        match self.settle(card, s) {
            Some(address) => self.open(card, address, s),
            None => Stage::Waiting(HotspotProblem::Refused),
        }
    }

    /// The card is one with guests and has an address among them.
    fn settle(&mut self, card: &Interface, s: &Scene<'_>) -> Option<Ipv4Addr> {
        let before = self.kept.address.as_deref().and_then(|a| a.parse().ok());
        let address = subnet::choose(before, &s.around(&card.name))?;
        let fixed = Ipv4Request::Static(StaticIpv4 {
            address,
            prefix: subnet::PREFIX,
            gateway: None,
            dns: Vec::new(),
        });
        // shared first: from then on the card is closed
        let shared = s.kernel.share(&card.name, self.share());
        if shared
            .and_then(|()| s.kernel.give(&card.name, &fixed))
            .is_err()
        {
            leave(s, None);
            return None;
        }
        let mut kept = self.kept.clone();
        kept.address = Some(address.to_string());
        self.keep(kept);
        Some(address)
    }

    fn open(&mut self, card: &Interface, address: Ipv4Addr, s: &Scene<'_>) -> Stage {
        match (self.opens)(address, self.news.clone()) {
            Ok(desks) => {
                let card_name = card.name.clone();
                let r = Running {
                    card: card_name,
                    address,
                    desks,
                };
                self.go_on(r, card, s)
            }
            Err(_) => {
                leave(s, None);
                Stage::Waiting(HotspotProblem::Refused)
            }
        }
    }

    fn go_on(&self, mut r: Running, card: &Interface, s: &Scene<'_>) -> Stage {
        let share = self.share();
        if ![Share::No, share].contains(&share_of(card)) {
            let _ = s.kernel.share(&card.name, share);
        }
        let names = r.desks.names.set(Plan {
            rest: s.names.clone(),
            ..Plan::default()
        });
        if names {
            return Stage::On(r);
        }
        leave(s, None);
        Stage::Waiting(HotspotProblem::Refused)
    }

    /// Where it stands (`internet`: this device has one).
    fn state(&self, s: &Scene<'_>, internet: bool) -> Hotspot {
        let (phase, problem) = match &self.stage {
            Stage::Off => (HotspotPhase::Off, None),
            Stage::Asking(..) | Stage::Airing(_) => (HotspotPhase::Starting, None),
            Stage::On(_) => (HotspotPhase::On, None),
            Stage::Waiting(p) => (HotspotPhase::Waiting, Some(*p)),
        };
        let on = match &self.stage {
            Stage::On(r) => Some(r),
            _ => None,
        };
        let guests = on.map(|r| r.desks.addresses.guests()).unwrap_or_default();
        let guest = |g: ultar_netproto::dhcp::server::Guest| HotspotGuest {
            name: g.name,
            address: g.address.to_string(),
            mac: g.mac.map(|b| format!("{b:02x}")).join(":"),
        };
        let can = |i: &&Interface| !i.wireless || self.air.may();
        let cards = s
            .list
            .iter()
            .filter(|i| Some(i.name.as_str()) != s.internet)
            .filter(can);
        Hotspot {
            phase,
            problem,
            settings: self.kept.settings.clone(),
            interface: on.map(|r| r.card.clone()),
            address: on.map(|r| format!("{}/{}", r.address, subnet::PREFIX)),
            network: on.and_then(|_| self.air.name()),
            internet,
            guests: guests
                .into_iter()
                .filter(|g| self.air.inside(g.mac))
                .map(guest)
                .collect(),
            cards: cards
                .map(|i| HotspotCard {
                    interface: i.name.clone(),
                    wireless: i.wireless,
                })
                .collect(),
        }
    }

    /// What is news about it.
    pub fn changed(&mut self, s: &Scene<'_>, internet: bool) -> Option<Hotspot> {
        let now = self.state(s, internet);
        (self.told.as_ref() != Some(&now)).then(|| {
            self.told = Some(now.clone());
            now
        })
    }
}

/// What the kernel shares over `i`.
pub fn share_of(i: &Interface) -> Share {
    i.ipv4.as_ref().and_then(|v| v.share).unwrap_or(Share::No)
}

/// Every card but `keep` that has guests is one like the others again.
fn leave(s: &Scene<'_>, keep: Option<&str>) {
    let shared = |i: &&Interface| share_of(i) != Share::No && Some(i.name.as_str()) != keep;
    for i in s.list.iter().filter(shared) {
        // (first its address goes, so that it is closed as long as it has the old one)
        let _ = s.kernel.give(&i.name, &Ipv4Request::Dhcp);
        let _ = s.kernel.share(&i.name, Share::No);
    }
}

#[cfg(test)]
#[path = "hotspot_tests.rs"]
mod tests;
