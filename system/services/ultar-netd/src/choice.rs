//! Which network carries the internet (OFFEN-PLAN 8.2a, 8.2b): the candidates go to the calm choice
//! ([`crate::metric`]), its answer to the kernel as metrics; the internet check ([`crate::internet`])
//! runs on the chosen network, and what it finds counts against that one for a while.

use crate::internet::{self, Network, Prober, Target};
use crate::metric::{self, Candidate, Chooser, Mode};
use crate::rate::Rates;
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{Internet, NetworkId, NetworkRate};
use ultar_hal_linux::net::Interfaces;

/// How long a failed internet check counts against an interface before it gets another chance.
const NO_INTERNET_FOR: Duration = Duration::from_secs(300);

/// The choice and the check.
pub struct Choice {
    target: Target,
    prober: Option<Prober>,
    /// Calm switching.
    chooser: Chooser,
    /// Interfaces whose router had no internet at the last check, and when that was seen.
    no_internet: Vec<(String, Instant)>,
    /// How fast the internet behind the networks is, and the router of the one in use.
    rates: Rates,
    in_use: Option<(NetworkId, String)>,
    pub(crate) started: Instant,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            target: Target::parse(internet::DEFAULT_TARGET).unwrap_or(Target {
                host: "ultar.code-craft.tech".into(),
                port: 443,
            }),
            prober: None,
            chooser: Chooser::default(),
            no_internet: Vec::new(),
            rates: Rates::default(),
            in_use: None,
            started: Instant::now(),
        }
    }
}

impl Choice {
    /// The address the check connects to.
    pub fn target(&mut self, t: Target) {
        self.target = t;
    }

    /// Starts the check.
    pub fn start(&mut self) {
        self.prober = Some(Prober::start(self.target.clone()));
    }

    /// The device's state that moves the choice (energy saving).
    pub fn mode(&mut self, mode: Mode) {
        self.chooser.mode = mode;
    }

    /// The interface that carries the internet now.
    pub fn current(&self) -> Option<&str> {
        self.chooser.current()
    }

    /// The metric of `c` as the device is now.
    pub fn metric(&self, c: &Candidate) -> u32 {
        metric::metric(c, self.chooser.mode)
    }

    /// Whether the last check through `name` found no internet.
    pub fn without_internet(&self, name: &str) -> bool {
        self.no_internet.iter().any(|(n, _)| n == name)
    }

    /// `received` bytes came so far over `network`, which carries the internet through `router`.
    pub fn count(&mut self, network: NetworkId, router: String, received: u64) {
        let timing = self.prober.as_ref().map(Prober::timing).unwrap_or_default();
        let now = self.started.elapsed().as_millis() as u64;
        if self.rates.look(&network, received, timing, now) {
            if let Some(p) = &self.prober {
                p.again();
            }
        }
        self.in_use = Some((network, router));
    }

    /// The internet rate of `network` behind `router` in Mbit/s, if known.
    pub fn rate(&self, network: &NetworkId, router: &str) -> Option<u32> {
        let shared = self.in_use.as_ref().filter(|(_, r)| r == router);
        let own = self.rates.of(network);
        own.or_else(|| shared.and_then(|(n, _)| self.rates.of(n)))
    }

    /// Every rate that is known.
    pub fn rates(&self) -> Vec<NetworkRate> {
        self.rates.all()
    }

    /// The network the check runs on.
    pub fn check(&self, network: Option<Network>) {
        if let Some(p) = &self.prober {
            p.network(network);
        }
    }

    /// The check's answer while a link is connected (`online`); a link without connection is
    /// offline, a check without answer yet is still checking.
    pub fn internet(&self, online: bool) -> Internet {
        match (&self.prober, online) {
            (_, false) => Internet::Offline,
            (Some(p), true) => match p.result() {
                Internet::Offline => Internet::Checking,
                r => r,
            },
            (None, true) => Internet::Checking,
        }
    }

    /// Notes what the check said about the interface in use.
    pub fn note(&mut self) {
        let result = self.prober.as_ref().map(Prober::result);
        if let Some(name) = self.chooser.current().map(str::to_owned) {
            match result {
                Some(Internet::LocalOnly) if !self.without_internet(&name) => {
                    self.no_internet.push((name, Instant::now()));
                }
                Some(Internet::Connected) => self.no_internet.retain(|(n, _)| n != &name),
                _ => {}
            }
        }
        self.no_internet
            .retain(|(_, t)| t.elapsed() < NO_INTERNET_FOR);
    }

    /// Chooses among `list` and gives the kernel the metrics for it (on a kernel without them
    /// nothing happens). Returns the name of the chosen one.
    pub fn steer(&mut self, interfaces: &Interfaces, list: &[Candidate]) -> Option<String> {
        let mode = self.chooser.mode;
        let now = self.started.elapsed().as_millis() as u64;
        let chosen = self.chooser.choose(list, mode, now).map(str::to_owned);
        let kernel = interfaces.list();
        for (name, m) in metric::kernel_metrics(list, mode, chosen.as_deref()) {
            let state = kernel.iter().find(|i| i.name == name);
            let state = state.and_then(|i| i.ipv4.as_ref());
            if state.and_then(|v| v.metric).is_some_and(|h| h != m) {
                let _ = interfaces.set_metric(&name, Some(m));
            }
            let way_out = list.iter().any(|c| c.name == name && !c.local_only);
            if state.and_then(|v| v.way_out).is_some_and(|w| w != way_out) {
                let _ = interfaces.set_way_out(&name, way_out);
            }
        }
        chosen
    }
}
