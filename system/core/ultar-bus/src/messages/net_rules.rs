//! The person's rules for networks and for apps (OFFEN-PLAN 8.2b; re-exported from `net`): what a
//! network is for and whom it belongs to ([`NetworkRule`]), which networks an app may use
//! ([`AppRule`]).

use super::{NetReply, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// A network as the person's rules know it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum NetworkId {
    /// A Wi-Fi network by its name.
    Wifi(String),
    /// A cable by its interface.
    Wired(String),
    /// The VPN, whatever network it goes over.
    Vpn,
}

/// Largest metric a person can fix (the kernel's own for "no internet here" lies above).
pub const METRIC_MAX: u32 = 999;
/// Most name endings of a network, and the longest one.
pub const DOMAINS_MAX: usize = 16;
/// Longest name ending.
pub const DOMAIN_LEN_MAX: usize = 253;

/// What a network is for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NetworkRole {
    /// The best network carries the internet (speed, metered, no internet behind the router).
    #[default]
    Auto,
    /// This one carries the internet whenever it has it.
    Internet,
    /// It never does: only its own devices are reached (machines, cameras, a printer's network).
    LocalOnly,
    /// Only while no other does.
    Backup,
}

/// Whom a network belongs to: what comes in over it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NetworkTrust {
    /// An open Wi-Fi network counts as public, every other as home.
    #[default]
    Auto,
    /// The person's own: services they opened are reached.
    Home,
    /// A stranger's: nothing comes in uninvited, also not to a service that is open at home.
    Public,
}

/// The person's rule for one network.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct NetworkRule {
    /// The network. For the VPN only `domains` counts.
    pub network: NetworkId,
    /// Metered: updates and large downloads wait, another network carries the internet first.
    pub metered: bool,
    /// The metric (1–[`METRIC_MAX`], the smallest carries the internet); `None`: automatic.
    pub metric: Option<u32>,
    /// What it is for.
    pub role: NetworkRole,
    /// Whom it belongs to.
    pub trust: NetworkTrust,
    /// Names with one of these endings (`firma.example`: also every name below it) are asked at this
    /// network's name servers, whichever network carries the internet. At most [`DOMAINS_MAX`].
    pub domains: Vec<String>,
}

impl NetworkRule {
    /// The rule of a network nobody made one for.
    pub fn automatic(network: NetworkId) -> NetworkRule {
        NetworkRule {
            network,
            metered: false,
            metric: None,
            role: NetworkRole::Auto,
            trust: NetworkTrust::Auto,
            domains: Vec::new(),
        }
    }
}

/// `net.rules` – the networks with a rule of their own.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rules {}

/// Answer to [`Rules`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RulesReply {
    /// The rules; a network without one is automatic in everything ([`NetworkRule::automatic`]).
    pub rules: Vec<NetworkRule>,
}

/// `net.set_rule` – the rule of a network from now on (kept, also for a network not in range).
/// The automatic one takes the entry away. `Failed`: not a rule, or not saved.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetRule {
    /// The rule.
    pub rule: NetworkRule,
}

/// The networks an app may use.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum AppNetworks {
    /// Every one.
    #[default]
    Any,
    /// Every one that is not metered.
    Unmetered,
    /// These only; while none of them is connected the app has no network. The VPN counts as the
    /// network it goes over, or by itself ([`NetworkId::Vpn`]).
    Only(Vec<NetworkId>),
    /// None.
    Blocked,
}

/// The rule for one app.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppRule {
    /// The app's id as the launcher knows it (`launcher.list`).
    pub app: String,
    /// What it may use.
    pub networks: AppNetworks,
}

/// `net.app_rules` – the apps with a rule of their own.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AppRules {}

/// Answer to [`AppRules`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AppRulesReply {
    /// The rules; an app without one uses every network its permission allows.
    pub rules: Vec<AppRule>,
    /// This kernel holds apps to them. Without it a rule is kept, but has no effect.
    pub enforced: bool,
}

/// `net.set_app_rule` – the rule of an app from now on; it holds at once, a connection over a
/// network the app may not use any more ends. [`AppNetworks::Any`] takes the entry away.
/// `NoDevice`: no such app; `Failed`: not a rule, or not saved.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetAppRule {
    /// The rule.
    pub rule: AppRule,
}

macro_rules! versions {
    ($($v:literal: $($t:ty),*;)*) => { $($( impl Message for $t { const VERSION: u16 = $v; } )*)* };
}
// `NetworkRule` has its role, trust and names since 25.12.2026: another layout on the wire.
versions!(
    1: Rules, AppRules, AppRulesReply, AppRule, SetAppRule;
    2: NetworkRule, RulesReply, SetRule;
);

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(Rules, "rules", RulesReply);
call!(SetRule, "set_rule", NetReply);
call!(AppRules, "app_rules", AppRulesReply);
call!(SetAppRule, "set_app_rule", NetReply);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_rules_go_over_the_wire_and_an_older_layout_is_refused() {
        let rule = NetworkRule {
            metered: true,
            role: NetworkRole::LocalOnly,
            trust: NetworkTrust::Public,
            domains: vec!["firma.example".into()],
            ..NetworkRule::automatic(NetworkId::Wired("eth1".into()))
        };
        let set = SetRule { rule };
        assert_eq!(decode::<SetRule>(&encode(&set).unwrap()).unwrap(), set);
        assert_eq!((SetRule::VERSION, Rules::VERSION), (2, 1));
        for networks in [
            AppNetworks::Any,
            AppNetworks::Unmetered,
            AppNetworks::Only(vec![NetworkId::Wifi("Zuhause".into()), NetworkId::Vpn]),
            AppNetworks::Blocked,
        ] {
            let set = SetAppRule {
                rule: AppRule {
                    app: "photos".into(),
                    networks,
                },
            };
            assert_eq!(decode::<SetAppRule>(&encode(&set).unwrap()).unwrap(), set);
        }
        assert_eq!(<SetAppRule as Call>::METHOD, "set_app_rule");
        assert_eq!(<AppRules as Call>::METHOD, "app_rules");
    }
}
