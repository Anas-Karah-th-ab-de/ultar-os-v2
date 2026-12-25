//! What the service does beside the interfaces: the settings it follows, IPv6 ([`crate::ipv6`]),
//! the radio switches, and the sign-in at a cable ([`crate::cable`]).

use super::{outcome, NetService, FIXED6, RADIOS};
use crate::cable::{CableSide, Wire};
use crate::hotspot::air;
use crate::sign_in::OverBus;
use crate::wifi::care::{self, Care};
use crate::wifi::{roam, Command};
use crate::{chip, ipv6, time};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{NetOutcome, SetIpv6, SignIn, WiredSignIn};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_hal::HalError;
use ultar_hal_linux::net::{Interface, Ipv4Request};
use ultar_hal_linux::rfkill::RadioKind;
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus};

/// The settings are asked for at most this often: a settings service that is not there must not
/// keep a helper thread of this service busy.
const ASK_EVERY: Duration = Duration::from_secs(30);

/// IPv6: the kernel's switch and the fixed addresses.
pub struct Six {
    side: ipv6::Ipv6Side,
    fixed: ipv6::Fixed,
}

impl Six {
    /// The switch of the kernel below `root`, the addresses kept below `state`.
    pub fn load(root: &Path, state: &Path) -> Six {
        Six {
            side: ipv6::Ipv6Side::new(root),
            fixed: store::load(&state.join(FIXED6)).unwrap_or_default(),
        }
    }
}

/// What follows the settings besides IPv6.
#[derive(Default)]
pub struct Follow {
    /// What the clock chip keeps.
    pub(super) chip: chip::Chip,
    /// What the Wi-Fi cards do beside connecting.
    care: Care,
    /// When the settings service may be asked again (`None`: at once).
    ask: Option<Instant>,
}

/// The sign-in at a cable: the thread that does it, and what is kept (0600).
pub struct Cables {
    side: CableSide,
    file: PathBuf,
    sign_in: Option<SignIn>,
}

impl Cables {
    /// The sign-in kept below `dir`.
    pub fn load(dir: &Path) -> Cables {
        let file = dir.join("cable-eap");
        Cables {
            side: CableSide::default(),
            sign_in: store::load(&file).ok(),
            file,
        }
    }
}

/// `aa:bb:cc:dd:ee:ff` as bytes.
fn mac_of(text: &str) -> Option<[u8; 6]> {
    let mut mac = [0; 6];
    let mut parts = text.split(':');
    for b in &mut mac {
        *b = u8::from_str_radix(parts.next()?, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

impl NetService {
    /// The sign-in for cables, if one is kept.
    pub(super) fn start_cables(&mut self, bus: &Bus<'_, Self>) {
        self.follow_cables();
        if self.cable.sign_in.is_some() {
            self.run_cables(bus);
        } else {
            bus.retain(&WiredSignIn::default());
        }
    }

    fn run_cables(&mut self, bus: &Bus<'_, Self>) {
        let poster = bus.poster();
        let news = Box::new(move |state: WiredSignIn, renew: Option<String>| {
            let _ = poster.post(Box::new(move |svc: &mut NetService, bus| {
                bus.retain(&state);
                if let Some(name) = renew {
                    // the switch lets this device in only now: ask for the address at once
                    let _ = svc.interfaces.set_ipv4(&name, &Ipv4Request::Renew);
                }
            }));
        });
        let helper = Box::new(OverBus(bus.client().clone()));
        let sign_in = self.cable.sign_in.clone();
        self.cable.side.sign_in(sign_in, helper, news);
    }

    /// Tells the thread which cables are plugged in.
    pub(super) fn follow_cables(&mut self) {
        let wire = |i: Interface| {
            Some(Wire {
                index: self.interfaces.index(&i.name)?,
                mac: mac_of(i.mac.as_deref()?)?,
                name: i.name,
            })
        };
        let list = self.interfaces.list().into_iter();
        let ours = |i: &Interface| !i.wireless && i.up && !super::hotspot::guests(i);
        let wires = list.filter(ours).filter_map(wire);
        self.cable.side.wires(wires.collect());
    }

    /// `net.set_wired_sign_in`.
    pub(super) fn set_wired_sign_in(
        &mut self,
        s: Option<SignIn>,
        bus: &Bus<'_, Self>,
    ) -> NetOutcome {
        let file = &self.cable.file;
        let kept = match &s {
            Some(s) => store::save(file, s).is_ok(),
            None => !file.exists() || std::fs::remove_file(file).is_ok(),
        };
        if !kept {
            return NetOutcome::Failed;
        }
        let off = s.is_none();
        self.cable.sign_in = s;
        self.run_cables(bus);
        if off {
            bus.retain(&WiredSignIn::default());
        }
        NetOutcome::Done
    }

    /// Asks the settings service for the settings this service follows, until it answered once.
    pub(super) fn read_settings(&mut self, bus: &Bus<'_, Self>) {
        let known = time::known() && self.six.side.known() && self.follow.chip.known();
        if known && self.hotspot.known() || self.follow.ask.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.follow.ask = Some(Instant::now() + ASK_EVERY);
        let _ = bus.later(|client| {
            let get = |key: &str| {
                let get = Get {
                    key: key.to_owned(),
                };
                let reply = client.call(&get, Duration::from_secs(2)).ok()?;
                Some((key.to_owned(), reply.value?))
            };
            let keys = [
                chip::KEY,
                chip::ZONE,
                time::KEY,
                ipv6::KEY,
                air::KEY,
                roam::KEY,
            ];
            let all = keys.into_iter().chain(care::KEYS);
            let values: Vec<_> = all.filter_map(get).collect();
            Box::new(move |svc: &mut NetService, bus: &Bus<'_, NetService>| {
                for (key, value) in &values {
                    svc.on_setting(key, value, bus);
                }
            })
        });
    }

    /// A setting changed, or was read at the start.
    pub(super) fn on_setting(&mut self, key: &str, value: &SettingValue, bus: &Bus<'_, Self>) {
        time::on_setting(key, value);
        self.follow.chip.on_setting(key, value);
        self.follow_chip(bus);
        self.six.side.on_setting(key, value);
        if key == ipv6::KEY {
            self.follow_ipv6(bus);
            self.publish(bus);
        }
        if self.hotspot.on_setting(key, value) {
            self.publish(bus);
        }
        if let (roam::KEY, SettingValue::Flag(on)) = (key, value) {
            self.wifi.send(Command::Roaming(*on));
        }
        if self.follow.care.on_setting(key, value) {
            self.wifi.send(Command::Care(self.follow.care));
        }
    }

    /// Puts the clock right when its chip keeps the local time.
    pub(super) fn follow_chip(&mut self, bus: &Bus<'_, Self>) {
        if let Some(back) = self.follow.chip.follow() {
            let line = Record::new(Level::Info, "netd.clock_chip_local");
            bus.log(line.count("seconds", back.unsigned_abs()));
        }
    }

    /// Gives the kernel the switch of IPv6.
    pub(super) fn follow_ipv6(&self, bus: &Bus<'_, Self>) {
        if self.six.side.apply().is_err() {
            bus.log(Record::new(Level::Warn, "netd.ipv6_not_switched"));
        }
    }

    /// Sets a fixed IPv6 address on a wired interface (or lets the network decide) and keeps the
    /// wish; `net.set_ipv6`.
    pub fn set_ipv6(&mut self, c: &SetIpv6) -> NetOutcome {
        let Some(request) = ipv6::request(&c.config) else {
            return NetOutcome::Failed;
        };
        let wired = |i: &Interface| i.name == c.interface && !i.wireless;
        if !self.interfaces.list().iter().any(wired) {
            return NetOutcome::NoDevice;
        }
        match self.interfaces.set_ipv6(&c.interface, &request) {
            Ok(()) => {
                self.six.fixed.note(&c.interface, &c.config);
                let kept = store::save(&self.state_dir.join(FIXED6), &self.six.fixed);
                kept.map_or(NetOutcome::Failed, |()| NetOutcome::Done)
            }
            Err(HalError::NotSupported) => NetOutcome::Unsupported,
            Err(HalError::NotFound) => NetOutcome::NoDevice,
            Err(_) => NetOutcome::Failed,
        }
    }

    /// Fixed IPv6 addresses the kernel does not hold (after a restart, a re-plugged card) go back.
    pub(super) fn keep_fixed6(&self, list: &[Interface]) {
        for (name, config) in &self.six.fixed.entries {
            let lost = |i: &Interface| {
                &i.name == name && i.ipv6.as_ref().is_some_and(|s| s.on && !s.fixed)
            };
            if let (true, Some(r)) = (list.iter().any(lost), ipv6::request(config)) {
                let _ = self.interfaces.set_ipv6(name, &r);
            }
        }
    }

    /// Says what changed about IPv6.
    pub(super) fn publish_ipv6(&mut self, list: &[Interface], bus: &Bus<'_, Self>) {
        if let Some(state) = self.six.side.changed(list) {
            bus.retain(&state);
        }
    }

    /// Switches the Wi-Fi radio (and leaves airplane mode when it is switched on).
    pub fn set_wifi(&mut self, on: bool) -> NetOutcome {
        let wlan: Vec<_> = self
            .rfkill
            .radios()
            .into_iter()
            .filter(|r| r.kind == RadioKind::Wlan)
            .collect();
        if wlan.is_empty() {
            return NetOutcome::NoDevice;
        }
        if on && wlan.iter().any(|r| r.hard) {
            return NetOutcome::SwitchOff;
        }
        let result = outcome(self.rfkill.set(RadioKind::Wlan, !on));
        if result == NetOutcome::Done {
            self.saved.wifi_on = on;
            if on {
                self.saved.airplane = false;
            }
        }
        result
    }

    /// Switches airplane mode: every radio off, or back as wanted before.
    pub fn set_airplane(&mut self, on: bool) -> NetOutcome {
        let radios = self.rfkill.radios();
        if radios.is_empty() {
            return NetOutcome::NoDevice;
        }
        for kind in RADIOS {
            if !radios.iter().any(|r| r.kind == kind) {
                continue;
            }
            let block = on || (kind == RadioKind::Wlan && !self.saved.wifi_on);
            if let Err(e) = self.rfkill.set(kind, block) {
                return outcome(Err(e));
            }
        }
        self.saved.airplane = on;
        NetOutcome::Done
    }
}
