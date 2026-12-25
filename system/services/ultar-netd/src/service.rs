//! The network service: state from the kernel, radio switches, the bus side.

use crate::choice::Choice;
use crate::hotspot::Sharing;
use crate::internet::{self, Target};
use crate::metric::Mode;
use crate::wired::{self, Fixed};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{
    AppRules, Forget, HotspotPassword, KeepIpv4, LinkState, NetLink, NetOutcome, NetReply, NetState,
    Rates, RatesReply, RevertIpv4, RulesReply, SetAirplane, SetAppRule, SetHotspot, SetIpv4,
    SetIpv6, SetRule, SetWifi, SetWiredSignIn, TryIpv4, WifiRadio, Wired, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, Topic};
use ultar_hal::HalError;
use ultar_hal_linux::net::{Interface, Interfaces};
use ultar_hal_linux::rfkill::{RadioKind, Rfkill};
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus, Service};

/// A Wi-Fi adapter the kernel lists under no interface yet (only its radio switch).
const WIFI_PRESENT: ultar_bus::messages::net::WifiLink = ultar_bus::messages::net::WifiLink {
    phase: ultar_bus::messages::net::WifiPhase::Disconnected,
    ssid: None,
    signal_percent: None,
    address: None,
    router: None,
    dns: Vec::new(),
};

/// How often the links and switches are read again.
pub const TICK: Duration = Duration::from_secs(3);
/// The files of the state directory.
const SAVED: &str = "net";
const FIXED: &str = "ipv4";
const FIXED6: &str = "ipv6";
const RADIOS: [RadioKind; 3] = [RadioKind::Wlan, RadioKind::Bluetooth, RadioKind::Wwan];

/// What is kept across restarts.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved {
    /// Wi-Fi radio wanted on.
    pub wifi_on: bool,
    /// Airplane mode wanted on.
    pub airplane: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            wifi_on: true,
            airplane: false,
        }
    }
}

/// The network service.
pub struct NetService {
    interfaces: Interfaces,
    rfkill: Rfkill,
    /// Where the wishes, the fixed configurations and the rules are kept.
    state_dir: PathBuf,
    saved: Saved,
    last: Option<NetState>,
    pub(crate) wifi: crate::calls::WifiSide,
    fixed: Fixed,
    /// Which network carries the internet.
    choice: Choice,
    /// A configuration on trial (`net.try_ipv4`).
    trial: trial::Trials,
    /// The kernel's barrier (`net.firewall`).
    barrier: crate::firewall::Barrier,
    /// The person's rules for networks and apps.
    policy: rules::Policy,
    six: more::Six,
    /// The sign-in at a cable (802.1X).
    cable: more::Cables,
    /// The devices behind one of the cards that use this one's internet.
    hotspot: Sharing,
    /// What the clock chip keeps.
    chip: crate::chip::Chip,
    /// When the settings service may be asked again (`None`: at once).
    ask_settings: Option<Instant>,
}

fn outcome(result: Result<(), HalError>) -> NetOutcome {
    match result {
        Ok(()) => NetOutcome::Done,
        Err(HalError::NotSupported) => NetOutcome::NoDevice,
        Err(_) => NetOutcome::Failed,
    }
}

impl NetService {
    /// A service reading the kernel below `root`, keeping its wishes below `state_dir`.
    pub fn new(root: PathBuf, state_dir: PathBuf) -> Self {
        Self {
            interfaces: Interfaces::new(&root),
            barrier: crate::firewall::Barrier::new(&root),
            six: more::Six::load(&root, &state_dir),
            policy: rules::Policy::load(&root, &state_dir),
            ask_settings: None,
            chip: crate::chip::Chip::default(),
            cable: more::Cables::load(&state_dir),
            hotspot: Sharing::load(&state_dir),
            rfkill: Rfkill::new(&root),
            saved: store::load(&state_dir.join(SAVED)).unwrap_or_default(),
            wifi: crate::calls::WifiSide::new(state_dir.join("wifi"), None)
                .on_kernel(root == std::path::Path::new("/")),
            last: None,
            fixed: store::load(&state_dir.join(FIXED)).unwrap_or_default(),
            choice: Choice::default(),
            trial: trial::Trials::default(),
            state_dir,
        }
    }

    /// The address the internet check connects to (`host:port`).
    pub fn with_probe(mut self, target: Option<Target>) -> Self {
        if let Some(t) = target {
            self.choice.target(t);
        }
        self
    }

    /// Where the launcher says which app is which user (`--app-ids`).
    pub fn with_app_ids(mut self, ids: AppIds) -> Self {
        self.policy.ids = ids;
        self
    }

    /// Where `resolv.conf` is written (`--run`; `None`: not written).
    pub fn with_run_dir(mut self, run: Option<PathBuf>) -> Self {
        self.chip = crate::chip::Chip::new(run.as_deref());
        self.wifi.run_dir = run;
        self
    }

    /// The radio side of the Wi-Fi connection, only while the supplicant holds a connection:
    /// never the cable's values.
    fn wifi_radio(
        &self,
        list: &[ultar_hal_linux::net::Interface],
        wifi_link: Option<&NetLink>,
    ) -> Option<WifiRadio> {
        self.wifi
            .air
            .as_ref()
            .filter(|_| {
                wifi_link
                    .is_some_and(|l| l.state != LinkState::NoCarrier && l.state != LinkState::Off)
            })
            .map(|air| {
                let negotiated = (self.wifi.interface(list))
                    .and_then(|i| self.interfaces.wifi_negotiated(&i.name));
                wired::radio(air, negotiated.as_ref())
            })
    }

    /// The calls that answer by themselves: the rules, and all of the Wi-Fi side.
    fn other_request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == ultar_bus::messages::net::Rules::METHOD {
            let _ = request.respond::<ultar_bus::messages::net::Rules>(|_| {
                Ok(RulesReply {
                    rules: self.policy.rules.all(),
                })
            });
            return;
        }
        if request.method() == Rates::METHOD {
            let rates = self.choice.rates();
            let _ = request.respond::<Rates>(|_| Ok(RatesReply { rates }));
            return;
        }
        if request.method() == HotspotPassword::METHOD {
            return self.hotspot_password(request);
        }
        if request.method() == AppRules::METHOD {
            let _ = request.respond::<AppRules>(|_| Ok(self.app_rules()));
            return;
        }
        if request.method() == Forget::METHOD {
            if let Ok(f) = request.decode::<Forget>() {
                self.forget_rule(f.ssid);
            }
        }
        crate::calls::wifi_request(self, request, bus);
    }

    /// The state as the kernel shows it now.
    pub fn read(&self) -> NetState {
        let list = self.interfaces.list();
        let radios = self.rfkill.radios();
        let wlan: Vec<_> = radios
            .iter()
            .filter(|r| r.kind == RadioKind::Wlan)
            .collect();
        let wifi_present = list.iter().any(|i| i.wireless) || !wlan.is_empty();
        let wifi_on = wifi_present && wlan.iter().all(|r| !r.soft && !r.hard);
        // (a cable with guests is none this device is connected with)
        let guests: Vec<&str> =
            list.iter().filter(|i| hotspot::guests(i)).map(|i| i.name.as_str()).collect();
        let cable = |i: &&Interface| !i.wireless && i.up && !guests.contains(&i.name.as_str());
        let wired = list.iter().find(cable).map(|i| Wired {
            speed_mbit: i.speed_mbit,
        });
        let wifi_present = wifi_present || self.wifi.present();
        let ethernet: Vec<_> = list
            .iter()
            .filter(|i| !i.wireless)
            .map(wired::ethernet)
            .collect();
        let wifi_link = if wifi_present {
            wired::wifi(self.wifi.interface(&list), &self.wifi.link, wifi_on)
                .or_else(|| wired::wifi(None, &WIFI_PRESENT, wifi_on))
        } else {
            None
        };
        let wifi_radio = self.wifi_radio(&list, wifi_link.as_ref());
        let online = ethernet
            .iter()
            .chain(wifi_link.iter())
            .any(|l| l.state == LinkState::Connected && !guests.contains(&l.name.as_str()));
        let internet = self.choice.internet(online);
        NetState {
            wifi_present,
            wifi_on,
            wifi_switch_off: wlan.iter().any(|r| r.hard),
            ssid: self.wifi.link.ssid.clone(),
            signal_percent: self.wifi.link.signal_percent,
            wired,
            airplane: !radios.is_empty() && radios.iter().all(|r| r.soft || r.hard),
            airplane_possible: !radios.is_empty(),
            metered: self.metered(&list),
            networks_supported: self.wifi.present(),
            ethernet,
            wifi_link,
            internet,
            wifi_radio,
        }
    }

    /// The network the internet check runs on: the interface chosen for the default route,
    /// else the first connected one (cable before Wi-Fi).
    fn in_use(state: &NetState, chosen: Option<&str>) -> Option<internet::Network> {
        let connected = || {
            state
                .ethernet
                .iter()
                .chain(state.wifi_link.iter())
                .filter(|l| l.state == LinkState::Connected)
        };
        connected()
            .find(|l| Some(l.name.as_str()) == chosen)
            .or_else(|| connected().next())
            .map(|l| internet::Network {
                dns: l.dns.clone(),
                gateway: l.gateway.clone(),
            })
    }

    /// Sets a fixed address, DHCP or a renewal on a wired interface and keeps the wish.
    pub fn set_ipv4(&mut self, c: &SetIpv4) -> NetOutcome {
        let Some(request) = wired::request(&c.config) else {
            return NetOutcome::Failed;
        };
        if !self
            .interfaces
            .list()
            .iter()
            .any(|i| i.name == c.interface && !i.wireless)
        {
            return NetOutcome::NoDevice;
        }
        if self.hotspot.holds(&c.interface) {
            return NetOutcome::Failed; // (its address is the one its guests know)
        }
        match self.interfaces.set_ipv4(&c.interface, &request) {
            Ok(()) => {
                self.fixed.note(&c.interface, &c.config);
                NetOutcome::Done
            }
            Err(HalError::NotSupported) => NetOutcome::Unsupported,
            Err(HalError::NotFound) => NetOutcome::NoDevice,
            Err(_) => NetOutcome::Failed,
        }
    }

    /// Fixed addresses the kernel does not hold (after a restart, a re-plugged card) go back.
    fn keep_fixed(&mut self) {
        let list = self.interfaces.list();
        let free = |e: &&(String, _)| !self.hotspot.holds(&e.0);
        for (name, config) in self.fixed.entries.iter().filter(free) {
            let lost = list
                .iter()
                .any(|i| &i.name == name && i.ipv4.as_ref().is_some_and(|v| !v.fixed));
            if let (true, Some(r)) = (lost, wired::request(config)) {
                let _ = self.interfaces.set_ipv4(name, &r);
            }
        }
    }

    pub(crate) fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.read();
        let list = self.interfaces.list();
        self.publish_ipv6(&list, bus);
        self.wifi.radio(now.wifi_on);
        self.wifi.interfaces(&list);
        self.choice.note();
        self.count(&list);
        let candidates = self.candidates(&list);
        let chosen = self.choice.steer(&self.interfaces, &candidates);
        self.wifi.follow(chosen.clone(), bus);
        self.choice.check(Self::in_use(&now, chosen.as_deref()));
        // a network that is there for its own devices only names no servers for everybody
        let own = |i: &&Interface| crate::rules::local_only(self.rule(i));
        let local: Vec<&Interface> = list.iter().filter(own).collect();
        let everybody = |name: &str| !local.iter().any(|i| i.name == name);
        // (the servers of the network that carries the internet first)
        let mut wired: Vec<&NetLink> = now.ethernet.iter().filter(|l| everybody(&l.name)).collect();
        wired.retain(|l| l.state == LinkState::Connected);
        wired.sort_by_key(|l| Some(&l.name) != chosen.as_ref());
        let four = wired.iter().flat_map(|l| l.dns.clone());
        let six = list.iter().filter(|i| everybody(&i.name)).flat_map(crate::ipv6::dns);
        let wired_dns: Vec<String> = four.chain(six).collect();
        let names = local.iter().filter(|i| i.wireless).map(|i| i.name.clone());
        self.wifi.several.local = names.collect();
        self.follow_hotspot(&list, chosen.as_deref(), bus);
        let (own, refused) = self.follow_rules(&list);
        self.wifi.names(wired_dns, own, bus);
        if refused {
            bus.log(Record::new(Level::Warn, "netd.rule_refused"));
        }
        if self.last.as_ref() != Some(&now) {
            bus.retain(&now);
            self.last = Some(now);
        }
        if let Some(barrier) = self.barrier.changed() {
            bus.retain(&barrier);
        }
    }

    fn save(&self, bus: &Bus<'_, Self>) {
        if store::save(&self.state_dir.join(SAVED), &self.saved).is_err() {
            bus.log(Record::new(Level::Warn, "netd.not_saved"));
        }
    }
}

impl Service for NetService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        // The kernel starts the radios as its drivers like; the wanted state comes back.
        let saved = self.saved;
        if !self.rfkill.radios().is_empty() {
            if saved.airplane {
                let _ = self.set_airplane(true);
            } else if !saved.wifi_on {
                let _ = self.set_wifi(false);
            }
        }
        self.wifi.start(bus);
        self.start_cables(bus);
        self.start_hotspot(bus);
        self.keep_fixed();
        self.store_fixed(bus);
        self.choice.start();
        self.read_settings(bus);
        self.publish(bus);
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            ultar_bus::messages::vpn::VpnState::TOPIC,
            ultar_bus::messages::settings::Changed::TOPIC,
            ultar_bus::messages::power::PowerState::TOPIC,
        ]
    }

    fn event(&mut self, event: ultar_bus::RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == ultar_bus::messages::settings::Changed::TOPIC {
            if let Ok(c) = event.decode::<ultar_bus::messages::settings::Changed>() {
                self.on_setting(&c.key, &c.value, bus);
            }
            return;
        }
        if let Some(power) = crate::metric::power_of(&event) {
            self.choice.mode(Mode::of_power(&power)); // the choice follows at the next look
            return;
        }
        if let Ok(v) = event.decode::<ultar_bus::messages::vpn::VpnState>() {
            self.wifi.vpn_dns(v.dns, bus);
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let result = match request.method() {
            m if m == SetWifi::METHOD => request.decode::<SetWifi>().map(|c| self.set_wifi(c.on)),
            m if m == SetAirplane::METHOD => request
                .decode::<SetAirplane>()
                .map(|c| self.set_airplane(c.on)),
            m if m == SetIpv4::METHOD => request.decode::<SetIpv4>().map(|c| {
                // a plain change of the interface on trial ends the trial: the new wish wins
                let _ = self.keep_ipv4(&c.interface);
                let outcome = self.set_ipv4(&c);
                self.store_fixed(bus);
                outcome
            }),
            m if m == TryIpv4::METHOD => request.decode::<TryIpv4>().map(|c| {
                let set = SetIpv4 {
                    interface: c.interface,
                    config: c.config,
                };
                let outcome = self.try_ipv4(&set, Instant::now());
                self.store_fixed(bus);
                outcome
            }),
            m if m == KeepIpv4::METHOD => request.decode::<KeepIpv4>().map(|c| {
                let outcome = self.keep_ipv4(&c.interface);
                self.store_fixed(bus);
                outcome
            }),
            m if m == RevertIpv4::METHOD => request.decode::<RevertIpv4>().map(|c| {
                let outcome = self.revert_ipv4(&c.interface);
                self.store_fixed(bus);
                outcome
            }),
            m if m == SetRule::METHOD => request.decode::<SetRule>().map(|c| self.set_rule(c.rule)),
            m if m == SetAppRule::METHOD => request
                .decode::<SetAppRule>()
                .map(|c| self.set_app_rule(c.rule)),
            m if m == SetIpv6::METHOD => request.decode::<SetIpv6>().map(|c| self.set_ipv6(&c)),
            m if m == SetWiredSignIn::METHOD => (request.decode::<SetWiredSignIn>())
                .map(|c| self.set_wired_sign_in(c.sign_in, bus)),
            m if m == SetHotspot::METHOD => {
                request.decode::<SetHotspot>().map(|c| self.set_hotspot(c))
            }
            _ => return self.other_request(request, bus),
        };
        match result {
            Ok(outcome) => {
                // Kept before it is confirmed: a crash right after the answer loses nothing.
                self.save(bus);
                let _ = request.reply(&NetReply { outcome });
                self.publish(bus);
            }
            Err(_) => {
                let _ = request.fail(ErrorCode::BadPayload);
            }
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        // the settings service may have come after this one
        self.read_settings(bus);
        self.chip.note();
        self.follow_ipv6(bus);
        self.follow_cables();
        if self.trial_due(Instant::now()) {
            bus.log(Record::new(Level::Info, "netd.ipv4_taken_back"));
            self.store_fixed(bus);
        }
        self.keep_fixed();
        self.keep_fixed6(&self.interfaces.list());
        self.publish(bus);
    }
}

#[path = "trial.rs"]
mod trial;
#[path = "service_more.rs"]
mod more;
#[path = "service_hotspot.rs"]
mod hotspot;
#[path = "service_rules.rs"]
mod rules;
pub use rules::AppIds;

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
