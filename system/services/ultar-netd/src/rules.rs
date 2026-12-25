//! The person's rules (OFFEN-PLAN 8.2b): for a network – metered, a fixed metric, what it is for, whom
//! it belongs to, which names are its own – and for an app, which networks it may use. A Wi-Fi network
//! goes by its name, a cable by its interface. A rule follows the network, not the card: the phone's
//! hotspot stays metered wherever it is joined. Without a rule everything is automatic.

use serde::{Deserialize, Serialize};
use std::path::Path;
use ultar_bus::messages::net::{
    AppNetworks, AppRule, NetworkId, NetworkRole, NetworkRule, NetworkTrust, DOMAINS_MAX,
    METRIC_MAX,
};
use ultar_netproto::names::valid_ending;
use ultar_svckit::store::{self, StoreError};

/// Most networks with a rule of their own; the oldest goes first.
const MOST: usize = 128;
/// Most apps with one, most networks in one.
const MOST_APPS: usize = 256;
const MOST_ONLY: usize = 16;
/// Longest name (an SSID has 32 octets, an interface 15, an app's id 64).
const NAME: usize = 64;
/// The files of the state directory; the rules had another layout before 25.12.2026, in `OLD`.
const FILE: &str = "net-rules";
const OLD: &str = "rules";
const APPS: &str = "app-rules";

/// The rules for networks, kept across restarts; the newest last.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Rules {
    list: Vec<NetworkRule>,
}

/// The layout before the role: metered and the metric.
#[derive(Serialize, Deserialize)]
struct OldRules {
    list: Vec<(OldId, bool, Option<u32>)>,
}
#[derive(Serialize, Deserialize)]
enum OldId {
    Wifi(String),
    Wired(String),
}

impl From<OldRules> for Rules {
    fn from(old: OldRules) -> Rules {
        let new = |(id, metered, metric)| NetworkRule {
            metered,
            metric,
            ..NetworkRule::automatic(match id {
                OldId::Wifi(n) => NetworkId::Wifi(n),
                OldId::Wired(n) => NetworkId::Wired(n),
            })
        };
        Rules {
            list: old.list.into_iter().map(new).collect(),
        }
    }
}

fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME && !name.chars().any(char::is_control)
}

fn named(id: &NetworkId) -> bool {
    match id {
        NetworkId::Wifi(name) | NetworkId::Wired(name) => plain(name),
        NetworkId::Vpn => true,
    }
}

/// Whether `rule` can be kept: a name without control characters, a metric in range, endings that
/// are some; for the VPN nothing but those.
/// An ending as people write it (`*.Firma.example`, `.firma.example`, `firma.example.`).
fn as_ending(typed: &str) -> String {
    let t = typed.trim();
    let t = t
        .strip_prefix("*.")
        .or_else(|| t.strip_prefix('.'))
        .unwrap_or(t);
    t.strip_suffix('.').unwrap_or(t).to_ascii_lowercase()
}

fn valid(rule: &NetworkRule) -> bool {
    let only_names = || {
        let automatic = NetworkRule::automatic(NetworkId::Vpn);
        let domains = rule.domains.clone();
        *rule
            == NetworkRule {
                domains,
                ..automatic
            }
    };
    named(&rule.network)
        && rule.metric.is_none_or(|m| (1..=METRIC_MAX).contains(&m))
        && rule.domains.len() <= DOMAINS_MAX
        && rule.domains.iter().all(|d| valid_ending(d))
        && (rule.network != NetworkId::Vpn || only_names())
}

impl Rules {
    /// The rules kept below `dir`, also in the old layout.
    pub fn load(dir: &Path) -> Rules {
        match store::load(&dir.join(FILE)) {
            Err(StoreError::Missing) => {}
            r => return r.unwrap_or_default(),
        }
        store::load::<OldRules>(&dir.join(OLD)).map_or_else(|_| Rules::default(), Rules::from)
    }

    /// Keeps them below `dir`.
    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&dir.join(FILE), self)?;
        let _ = std::fs::remove_file(dir.join(OLD));
        Ok(())
    }

    /// All rules.
    pub fn all(&self) -> Vec<NetworkRule> {
        self.list.clone()
    }

    /// The rule of `network`.
    pub fn of(&self, network: &NetworkId) -> Option<&NetworkRule> {
        self.list.iter().find(|r| &r.network == network)
    }

    /// Takes `rule` in place of the network's old one; the automatic rule is none at all. `false`:
    /// not a rule.
    pub fn set(&mut self, mut rule: NetworkRule) -> bool {
        rule.domains.iter_mut().for_each(|d| *d = as_ending(d));
        rule.domains.dedup();
        if !valid(&rule) {
            return false;
        }
        self.drop_of(&rule.network);
        if rule != NetworkRule::automatic(rule.network.clone()) {
            if self.list.len() >= MOST {
                self.list.remove(0);
            }
            self.list.push(rule);
        }
        true
    }

    /// The network is forgotten: its rule goes with it.
    pub fn drop_of(&mut self, network: &NetworkId) -> bool {
        let before = self.list.len();
        self.list.retain(|r| &r.network != network);
        self.list.len() != before
    }
}

/// The network behind interface `name`, over which `ssid` is joined when it is a wireless one
/// (`None`: a wireless one without a connection).
pub fn network_of(name: &str, wireless: bool, ssid: Option<&str>) -> Option<NetworkId> {
    if wireless {
        ssid.map(|s| NetworkId::Wifi(s.to_owned()))
    } else {
        Some(NetworkId::Wired(name.to_owned()))
    }
}

/// Whether what comes in uninvited over a network is a stranger's: an open Wi-Fi network without a
/// rule, or one the person says so of.
pub fn public(rule: Option<&NetworkRule>, open_wifi: bool) -> bool {
    match rule.map_or(NetworkTrust::Auto, |r| r.trust) {
        NetworkTrust::Auto => open_wifi,
        NetworkTrust::Home => false,
        NetworkTrust::Public => true,
    }
}

/// Whether the network never carries the internet.
pub fn local_only(rule: Option<&NetworkRule>) -> bool {
    rule.is_some_and(|r| r.role == NetworkRole::LocalOnly)
}

/// The rules for apps, each with the user id its app had when it was made: the rule holds from the
/// start of the device, before the launcher has said which app is which user.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AppList {
    list: Vec<(AppRule, u32)>,
}

impl AppList {
    /// The rules kept below `dir`.
    pub fn load(dir: &Path) -> AppList {
        store::load(&dir.join(APPS)).unwrap_or_default()
    }

    /// Keeps them below `dir`.
    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&dir.join(APPS), self)
    }

    /// All rules.
    pub fn all(&self) -> Vec<AppRule> {
        self.list.iter().map(|(r, _)| r.clone()).collect()
    }

    /// User ids and what they may use.
    pub fn users(&self) -> impl Iterator<Item = (u32, &AppNetworks)> {
        self.list.iter().map(|(r, uid)| (*uid, &r.networks))
    }

    /// Takes `rule` for the app with user id `uid`; "every network" is no rule. `false`: not a rule.
    pub fn set(&mut self, rule: AppRule, uid: u32) -> bool {
        let fits = match &rule.networks {
            AppNetworks::Only(l) => (1..=MOST_ONLY).contains(&l.len()) && l.iter().all(named),
            _ => true,
        };
        if !fits || !plain(&rule.app) {
            return false;
        }
        self.list.retain(|(r, _)| r.app != rule.app);
        if rule.networks != AppNetworks::Any {
            if self.list.len() >= MOST_APPS {
                return false;
            }
            self.list.push((rule, uid));
        }
        true
    }

    /// What the launcher says now (`uid`: of an app, `None`: not installed). An app that is gone
    /// loses its rule, one installed anew keeps it under its new id. Whether anything changed.
    pub fn follow(&mut self, uid: impl Fn(&str) -> Option<u32>) -> bool {
        let before = self.clone();
        self.list.retain_mut(|(r, id)| match uid(&r.app) {
            Some(now) => {
                *id = now;
                true
            }
            None => false,
        });
        *self != before
    }
}

/// The launcher's list of installed apps and their user ids: lines `20003 = "photos"`.
pub fn installed(text: &str) -> Vec<(u32, String)> {
    let line = |l: &str| {
        let (uid, app) = l.split('#').next()?.split_once('=')?;
        let app = app.trim().strip_prefix('"')?.strip_suffix('"')?;
        Some((
            uid.trim().parse().ok()?,
            plain(app).then(|| app.to_owned())?,
        ))
    };
    text.lines().filter_map(line).collect()
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
