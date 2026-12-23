//! The person's rules for a network (OFFEN-PLAN 8.2b, N4): metered, and a fixed metric. A Wi-Fi
//! network goes by its name, a cable by its interface. A rule follows the network, not the card: the
//! phone's hotspot stays metered wherever it is joined. Without a rule a network is unmetered and its
//! metric automatic ([`crate::metric`]).

use serde::{Deserialize, Serialize};
use ultar_bus::messages::net::{NetworkId, NetworkRule, METRIC_MAX};

/// Most networks with a rule of their own; the oldest goes first.
const MOST: usize = 128;
/// Longest name (an SSID has 32 octets, an interface 15).
const NAME: usize = 64;

/// The rules, kept across restarts; the newest last.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Rules {
    list: Vec<NetworkRule>,
}

/// Whether `rule` can be kept: a name without control characters, a metric in range.
fn valid(rule: &NetworkRule) -> bool {
    let (NetworkId::Wifi(name) | NetworkId::Wired(name)) = &rule.network;
    !name.is_empty()
        && name.len() <= NAME
        && !name.chars().any(char::is_control)
        && rule.metric.is_none_or(|m| (1..=METRIC_MAX).contains(&m))
}

impl Rules {
    /// All rules.
    pub fn all(&self) -> Vec<NetworkRule> {
        self.list.clone()
    }

    /// The rule of the interface `name`, over which `ssid` is joined when it is a wireless one.
    pub fn of(&self, name: &str, wireless: bool, ssid: Option<&str>) -> Option<&NetworkRule> {
        self.list.iter().find(|r| match &r.network {
            NetworkId::Wifi(s) => wireless && Some(s.as_str()) == ssid,
            NetworkId::Wired(i) => !wireless && i == name,
        })
    }

    /// Takes `rule` in place of the network's old one; the automatic rule is none at all. `false`:
    /// not a rule.
    pub fn set(&mut self, rule: NetworkRule) -> bool {
        if !valid(&rule) {
            return false;
        }
        self.drop_of(&rule.network);
        if rule.metered || rule.metric.is_some() {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(network: NetworkId, metered: bool, metric: Option<u32>) -> NetworkRule {
        NetworkRule {
            network,
            metered,
            metric,
        }
    }

    #[test]
    fn a_rule_follows_the_network_and_not_the_card() {
        let mut rules = Rules::default();
        assert!(rules.set(rule(NetworkId::Wifi("Telefon".into()), true, None)));
        assert!(rules.set(rule(NetworkId::Wired("eth0".into()), false, Some(7))));
        let metered = |r: Option<&NetworkRule>| r.is_some_and(|r| r.metered);
        assert!(metered(rules.of("wlan0", true, Some("Telefon"))));
        assert!(metered(rules.of("wlan1", true, Some("Telefon"))));
        assert_eq!(rules.of("wlan0", true, Some("Zuhause")), None);
        assert_eq!(rules.of("wlan0", true, None), None);
        assert_eq!(
            rules.of("eth0", false, None).and_then(|r| r.metric),
            Some(7)
        );
        // a cable is never taken for a Wi-Fi network of the same name
        assert_eq!(rules.of("eth0", true, Some("eth0")), None);
        assert_eq!(rules.of("Telefon", false, Some("Telefon")), None);
    }

    #[test]
    fn the_automatic_rule_is_no_entry_and_a_forgotten_network_leaves_none() {
        let mut rules = Rules::default();
        let home = NetworkId::Wifi("Zuhause".into());
        assert!(rules.set(rule(home.clone(), true, Some(5))));
        assert!(rules.set(rule(home.clone(), true, None)));
        assert_eq!(rules.all().len(), 1);
        assert!(rules.set(rule(home.clone(), false, None)));
        assert!(rules.all().is_empty());
        assert!(rules.set(rule(home.clone(), true, None)));
        assert!(rules.drop_of(&home) && !rules.drop_of(&home));
    }

    #[test]
    fn odd_rules_are_refused_and_the_list_is_bounded() {
        let mut rules = Rules::default();
        for bad in [
            rule(NetworkId::Wifi(String::new()), true, None),
            rule(NetworkId::Wifi("a\nb".into()), true, None),
            rule(NetworkId::Wired("x".repeat(NAME + 1)), true, None),
            rule(NetworkId::Wired("eth0".into()), false, Some(0)),
            rule(NetworkId::Wired("eth0".into()), false, Some(METRIC_MAX + 1)),
        ] {
            assert!(!rules.set(bad));
        }
        for i in 0..MOST + 3 {
            assert!(rules.set(rule(NetworkId::Wifi(format!("n{i}")), true, None)));
        }
        assert_eq!(rules.all().len(), MOST);
        assert_eq!(rules.of("w", true, Some("n0")), None);
    }
}
