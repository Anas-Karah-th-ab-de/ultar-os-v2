//! What the service does beside interfaces and radios: the settings it follows, and IPv6
//! ([`crate::ipv6`]).

use super::{NetService, FIXED6};
use crate::{ipv6, time};
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{NetOutcome, SetIpv6};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_hal::HalError;
use ultar_hal_linux::net::Interface;
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus};

/// The settings are asked for at most this often: a settings service that is not there must not
/// keep a helper thread of this service busy.
const ASK_EVERY: Duration = Duration::from_secs(30);

impl NetService {
    /// Asks the settings service for the settings this service follows, until it answered once.
    pub(super) fn read_settings(&mut self, bus: &Bus<'_, Self>) {
        let known = time::known() && self.ipv6.known();
        if known || self.ask_settings.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.ask_settings = Some(Instant::now() + ASK_EVERY);
        let _ = bus.later(|client| {
            let get = |key: &str| {
                let get = Get {
                    key: key.to_owned(),
                };
                let reply = client.call(&get, Duration::from_secs(2)).ok()?;
                Some((key.to_owned(), reply.value?))
            };
            let values: Vec<_> = [time::KEY, ipv6::KEY].into_iter().filter_map(get).collect();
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
        self.ipv6.on_setting(key, value);
        if key == ipv6::KEY {
            self.follow_ipv6(bus);
            self.publish(bus);
        }
    }

    /// Gives the kernel the switch of IPv6.
    pub(super) fn follow_ipv6(&self, bus: &Bus<'_, Self>) {
        if self.ipv6.apply().is_err() {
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
                self.fixed6.note(&c.interface, &c.config);
                let kept = store::save(&self.state_dir.join(FIXED6), &self.fixed6);
                kept.map_or(NetOutcome::Failed, |()| NetOutcome::Done)
            }
            Err(HalError::NotSupported) => NetOutcome::Unsupported,
            Err(HalError::NotFound) => NetOutcome::NoDevice,
            Err(_) => NetOutcome::Failed,
        }
    }

    /// Fixed IPv6 addresses the kernel does not hold (after a restart, a re-plugged card) go back.
    pub(super) fn keep_fixed6(&self, list: &[Interface]) {
        for (name, config) in &self.fixed6.entries {
            let lost = |i: &Interface| {
                &i.name == name && i.ipv6.as_ref().is_some_and(|s| s.on && !s.fixed)
            };
            if let (true, Some(r)) = (list.iter().any(lost), ipv6::request(config)) {
                let _ = self.interfaces.set_ipv6(name, &r);
            }
        }
    }

    /// Says what changed about IPv6; the name servers of every interface with a link.
    pub(super) fn publish_ipv6(&mut self, bus: &Bus<'_, Self>) -> Vec<String> {
        let list = self.interfaces.list();
        if let Some(state) = self.ipv6.changed(&list) {
            bus.retain(&state);
        }
        list.iter().flat_map(ipv6::dns).collect()
    }
}
