//! The person's rules at work ([`crate::rules`]): what each network counts for the choice, what the
//! kernel holds ([`crate::guard`]), and which names are asked where ([`crate::names`]). All of it
//! follows from which network is behind which card, so it is worked out anew at every look.

use super::NetService;
use crate::dns::{self, Server};
use crate::guard::{self, Card, Guard};
use crate::metric::Candidate;
use crate::names::{NameService, Plan, Upstream};
use crate::rules::{installed, local_only, network_of, public, AppList, Rules};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use ultar_bus::messages::net::{
    AppNetworks, AppRule, AppRulesReply, NetOutcome, NetworkId, NetworkRole, NetworkRule,
};
use ultar_hal_linux::net::Interface;

/// Largest list of apps read.
const MOST_IDS: u64 = 256 * 1024;

/// Where the launcher says which app is which user.
#[derive(Clone, Debug, Default)]
pub struct AppIds {
    /// Its list (`--app-ids`).
    pub file: Option<PathBuf>,
    /// Who besides root may own it (`--app-ids-owner`).
    pub owner: u32,
    /// The apps' user ids (`--app-uids`): others in the list are no apps.
    pub uids: (u32, u32),
}

impl AppIds {
    /// The installed apps; `None`: no list one could trust.
    fn read(&self) -> Option<Vec<(u32, String)>> {
        let file = std::fs::File::open(self.file.as_ref()?).ok()?;
        let m = file.metadata().ok()?;
        let safe = m.is_file() && (m.uid() == 0 || m.uid() == self.owner) && m.mode() & 0o022 == 0;
        if !safe || m.len() > MOST_IDS {
            return None;
        }
        let text = std::io::read_to_string(std::io::Read::take(file, MOST_IDS)).ok()?;
        let mut list = installed(&text);
        list.retain(|(uid, _)| (self.uids.0..=self.uids.1).contains(uid));
        Some(list)
    }
}

/// The rules, and who holds them.
pub struct Policy {
    pub(super) rules: Rules,
    apps: AppList,
    guard: Guard,
    names: NameService,
    pub(super) ids: AppIds,
}

impl Policy {
    /// The rules kept below `state`, held by the kernel below `root`.
    pub fn load(root: &Path, state: &Path) -> Policy {
        Policy {
            rules: Rules::load(state),
            apps: AppList::load(state),
            guard: Guard::new(root),
            names: NameService::default(),
            ids: AppIds::default(),
        }
    }
}

/// `10.0.2.15/24` without the prefix.
fn host(address: Option<&String>) -> Option<std::net::Ipv4Addr> {
    address?.split('/').next()?.parse().ok()
}

impl NetService {
    /// The network behind `i`.
    fn network(&self, i: &Interface) -> Option<NetworkId> {
        network_of(&i.name, i.wireless, self.wifi.network(&i.name))
    }

    /// How fast the internet behind it is, if that is known: two cards at the same router share it.
    fn rate(&self, i: &Interface) -> Option<u32> {
        let router = i.ipv4.as_ref()?.gateway.as_deref()?;
        self.choice.rate(&self.network(i)?, router)
    }

    /// Counts what came over the network in use ([`crate::rate`]).
    pub(super) fn count(&mut self, list: &[Interface]) {
        let Some(i) = list
            .iter()
            .find(|i| Some(i.name.as_str()) == self.choice.current())
        else {
            return;
        };
        let bytes = i
            .ipv4
            .as_ref()
            .and_then(|v| Some((v.traffic?.0, v.gateway.clone()?)));
        if let (Some(network), Some((received, router))) = (self.network(i), bytes) {
            self.choice.count(network, router, received);
        }
    }

    /// The person's rule for it.
    pub(super) fn rule(&self, i: &Interface) -> Option<&NetworkRule> {
        self.policy.rules.of(&self.network(i)?)
    }

    /// The interfaces as the choice of the default route sees them.
    pub(super) fn candidates(&self, list: &[Interface]) -> Vec<Candidate> {
        let one = |i: &Interface| {
            let v = i.ipv4.as_ref()?;
            let rule = self.rule(i);
            let role = rule.map_or(NetworkRole::Auto, |r| r.role);
            Some(Candidate {
                metered: rule.is_some_and(|r| r.metered),
                fixed: rule.and_then(|r| r.metric),
                preferred: role == NetworkRole::Internet,
                backup: role == NetworkRole::Backup,
                local_only: local_only(rule),
                usable: i.up && v.address.is_some() && v.gateway.is_some() && !local_only(rule),
                no_internet: self.choice.without_internet(&i.name),
                measured_mbit: self.rate(i),
                name: i.name.clone(),
                wireless: i.wireless,
                speed_mbit: i.speed_mbit,
            })
        };
        list.iter().filter_map(one).collect()
    }

    /// Which network carries the internet now, and with it whose name servers are asked first:
    /// whatever asks them later in the same look goes by the new choice.
    pub(super) fn choose(&mut self, list: &[Interface]) -> Option<String> {
        self.choice.note();
        self.count(list);
        let candidates = self.candidates(list);
        let chosen = self.choice.steer(&self.interfaces, &candidates);
        self.wifi.lease = self.lease(list);
        chosen
    }

    /// `list` in the order in which its networks are asked for names. The one that carries the
    /// internet comes first, whichever it is: the names are for what goes over it. The others are
    /// asked only when it does not answer: one the person trusts before a metered one, a stranger's
    /// after both, then by their metric.
    fn as_asked<'a>(&self, list: &'a [Interface]) -> Vec<&'a Interface> {
        let candidates = self.candidates(list);
        let metric = |c: &Card| {
            let c = candidates.iter().find(|o| o.name == c.name);
            c.map_or((true, u32::MAX), |c| (!c.usable, self.choice.metric(c)))
        };
        let mut ranked: Vec<_> = self.cards(list).into_iter().zip(list).collect();
        ranked.sort_by_key(|(c, _)| (!c.internet, c.public, c.metered, metric(c)));
        ranked.into_iter().map(|(_, i)| i).collect()
    }

    /// The name servers for everybody, in that order: of each network those for IPv4, then those
    /// for IPv6; none of a network that is there for its own devices only.
    fn lease(&self, list: &[Interface]) -> Vec<String> {
        let four = |i: &Interface| match (i.wireless, &i.ipv4) {
            // (the Wi-Fi side is the first to know that a network was left)
            (true, _) => self.wifi.dns(&i.name),
            (false, Some(v)) if i.up && v.address.is_some() => v.dns.clone(),
            _ => Vec::new(),
        };
        let mut all = self.as_asked(list);
        all.retain(|i| !local_only(self.rule(i)));
        let servers = all.iter().flat_map(|i| [four(i), crate::ipv6::dns(i)]);
        servers.flatten().collect()
    }

    /// Whether the network that carries the internet is metered by the person's rule: the chosen
    /// interface, before a choice the first one that is up.
    pub(super) fn metered(&self, list: &[Interface]) -> bool {
        let chosen = self.choice.current();
        list.iter()
            .find(|i| Some(i.name.as_str()) == chosen)
            .or_else(|| list.iter().find(|i| i.up))
            .and_then(|i| self.rule(i))
            .is_some_and(|r| r.metered)
    }

    /// Keeps `rule` for its network (`net.set_rule`).
    pub fn set_rule(&mut self, rule: NetworkRule) -> NetOutcome {
        let mut rules = self.policy.rules.clone();
        if !rules.set(rule) || rules.save(&self.state_dir).is_err() {
            return NetOutcome::Failed;
        }
        self.policy.rules = rules;
        NetOutcome::Done
    }

    /// A Wi-Fi network is forgotten: its rule too.
    pub(super) fn forget_rule(&mut self, ssid: String) {
        let mut rules = self.policy.rules.clone();
        if rules.drop_of(&NetworkId::Wifi(ssid)) && rules.save(&self.state_dir).is_ok() {
            self.policy.rules = rules;
        }
    }

    /// `net.app_rules`.
    pub(super) fn app_rules(&self) -> AppRulesReply {
        AppRulesReply {
            rules: self.policy.apps.all(),
            enforced: self.policy.guard.holds(),
        }
    }

    /// Keeps `rule` for its app (`net.set_app_rule`).
    pub fn set_app_rule(&mut self, rule: AppRule) -> NetOutcome {
        let known = self.policy.ids.read().unwrap_or_default();
        let uid = known
            .iter()
            .find(|(_, app)| *app == rule.app)
            .map(|(uid, _)| *uid);
        let Some(uid) = uid.or((rule.networks == AppNetworks::Any).then_some(0)) else {
            return NetOutcome::NoDevice;
        };
        let mut apps = self.policy.apps.clone();
        if !apps.set(rule, uid) || apps.save(&self.state_dir).is_err() {
            return NetOutcome::Failed;
        }
        self.policy.apps = apps;
        NetOutcome::Done
    }

    /// The cards with the networks behind them.
    fn cards(&self, list: &[Interface]) -> Vec<Card> {
        let chosen = self.choice.current();
        let one = |i: &Interface| {
            let rule = self.rule(i);
            Card {
                name: i.name.clone(),
                network: self.network(i),
                metered: rule.is_some_and(|r| r.metered),
                public: public(rule, i.wireless && self.wifi.open(&i.name)),
                internet: Some(i.name.as_str()) == chosen,
            }
        };
        list.iter().map(one).collect()
    }

    /// The name servers of one card, asked over it.
    fn upstream(&self, i: &Interface) -> Upstream {
        let v4 = i.ipv4.as_ref();
        let four = v4.map(|v| v.dns.clone()).unwrap_or_default();
        let from = v4.and_then(|v| host(v.address.as_ref()));
        // (over IPv6 only where there is no other: the card cannot be chosen by its address there)
        let six = if four.is_empty() {
            crate::ipv6::dns(i)
        } else {
            Vec::new()
        };
        Upstream {
            servers: self.sockets(&dns::servers(&four, &six)),
            from,
        }
    }

    /// Whether the network behind `i` names servers.
    fn names_servers(&self, i: &Interface) -> bool {
        !self.upstream(i).servers.is_empty()
    }

    pub(super) fn sockets(&self, servers: &[Server]) -> Vec<std::net::SocketAddr> {
        let index = |name: &str| self.interfaces.index(name);
        servers.iter().filter_map(|s| s.socket(index)).collect()
    }

    /// Which names are asked where.
    fn plan(&self, list: &[Interface], cards: &[Card], tunnel: bool) -> Plan {
        let list = self.as_asked(list);
        let up = |n: &NetworkId| {
            let i = list
                .iter()
                .find(|i| i.up && self.network(i).as_ref() == Some(n));
            i.map(|i| self.upstream(i))
                .filter(|u| !u.servers.is_empty())
        };
        let vpn = Upstream {
            servers: self.sockets(&dns::servers(&self.wifi.vpn_dns, &[])),
            from: None,
        };
        let mut endings = Vec::new();
        for r in self.policy.rules.all() {
            let there = match r.network {
                NetworkId::Vpn => Some(vpn.clone()).filter(|v| !v.servers.is_empty()),
                ref n => up(n),
            };
            if let Some(u) = there {
                endings.extend(r.domains.iter().map(|d| (d.clone(), u.clone())));
            }
        }
        // Everybody else asks the servers of every network that is there: an app that may not use one
        // of them asks by itself, or its names would go where it may not.
        let asks = |i: &&Interface| i.up && !local_only(self.rule(i)) && self.names_servers(i);
        let asked: Vec<&Interface> = list.iter().copied().filter(asks).collect();
        let through = |l: &[String]| tunnel && l.iter().any(|n| n == guard::TUNNEL);
        let as_others = |l: &Vec<String>| {
            l.is_empty() || asked.iter().all(|i| l.contains(&i.name)) && tunnel == through(l)
        };
        let mut apps = Vec::new();
        for (uid, rule) in self.policy.apps.users() {
            let Some(l) = guard::cards_of(rule, cards, tunnel).filter(|l| !as_others(l)) else {
                continue;
            };
            let mine = list.iter().filter(|i| i.up && l.contains(&i.name));
            let mut own = mine
                .map(|i| self.upstream(i))
                .filter(|u| !u.servers.is_empty());
            let there = match through(&l) && !vpn.servers.is_empty() {
                true => Some(vpn.clone()),
                false => own.next(),
            };
            apps.push((uid, there.unwrap_or_default()));
        }
        Plan {
            endings,
            rest: Upstream {
                servers: self.sockets(&self.wifi.servers()),
                from: None,
            },
            apps,
        }
    }

    /// After every look at the network: the kernel's lines, and where names are asked. Whether
    /// programs ask this service now, and whether the kernel refused a rule for the first time.
    pub(super) fn follow_rules(&mut self, list: &[Interface]) -> (bool, bool) {
        if let Some(known) = self.policy.ids.read() {
            let uid = |app: &str| known.iter().find(|(_, a)| a == app).map(|(u, _)| *u);
            if self.policy.apps.follow(uid) {
                let _ = self.policy.apps.save(&self.state_dir);
            }
        }
        let cards = self.cards(list);
        let tunnel = self.interfaces.index(guard::TUNNEL).is_some();
        let mut lines = guard::lines(&cards, tunnel, self.policy.apps.users());
        lines.extend(self.hotspot.lines(rustix::process::geteuid().as_raw()));
        let refused = self.policy.guard.hold(&lines);
        let plan = self.plan(list, &cards, tunnel);
        (self.policy.names.set(plan), refused)
    }
}

#[cfg(test)]
#[path = "service_names_tests.rs"]
mod names_tests;
#[cfg(test)]
#[path = "service_rules_tests.rs"]
mod tests;
