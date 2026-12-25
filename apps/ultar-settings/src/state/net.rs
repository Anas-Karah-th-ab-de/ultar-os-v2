//! What Settings › Network shows beside the connection itself: the rules per network and per app
//! (OFFEN-PLAN 8.2b, 3.18), the sign-in at a network (8.5), the VPN and sharing the internet (8.1).

use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    AppNetworks, AppRulesReply, Hotspot, LinkState, NetState, NetworkId, NetworkRule, SignIn,
    WiredSignIn,
};
use ultar_bus::messages::vpn::VpnState;
use ultar_bus::Text;

/// A file of a sign-in the person chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyFile {
    /// The certificate of the company or the university.
    Authority,
    /// This device's own certificate.
    Certificate,
    /// Its key.
    Key,
}

impl KeyFile {
    /// Its place in [`SignInView::files`].
    pub const fn at(self) -> usize {
        self as usize
    }
}

/// What the picker was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picking {
    /// A file of the sign-in.
    SignIn(KeyFile),
    /// A tunnel's `.conf`.
    Vpn,
}

/// The sign-in being filled in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SignInView {
    /// The Wi-Fi network (`None`: a cable).
    pub ssid: Option<String>,
    /// What was said so far; the password only lives in its field.
    pub sign_in: SignIn,
    /// The names of the chosen files: authority, certificate, key.
    pub files: [Option<String>; 3],
    /// Save it and connect by itself.
    pub remember: bool,
    /// Which field is wrong, and why (`None` at a field: the whole sign-in).
    pub wrong: Option<(Option<SignInField>, Text)>,
    /// The answer is awaited.
    pub busy: bool,
    /// A file was chosen (or refused): the dialog is drawn again.
    pub chosen: bool,
}

/// The fields of the sign-in's dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInField {
    /// The person's name there.
    Identity,
    /// The password.
    Password,
    /// The server.
    Domain,
    /// The name said to everybody.
    Outer,
}

/// Sharing the internet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShareView {
    /// `net.hotspot` (`None`: the service does not tell it).
    pub state: Option<Hotspot>,
    /// What a guest types, while the person wants to see it.
    pub password: Option<Secret>,
}

/// Rules, sign-in, VPN and sharing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetMore {
    /// `net.rules` (`None`: the service knows none).
    pub rules: Option<Vec<NetworkRule>>,
    /// `net.app_rules` (`None`: the same).
    pub apps: Option<AppRulesReply>,
    /// The network whose rule is shown (`None`: the first).
    pub chosen: Option<NetworkId>,
    /// The networks ticked in the dialog of an app's networks.
    pub picked: Vec<NetworkId>,
    /// The sign-in being filled in.
    pub sign_in: SignInView,
    /// `net.wired_sign_in` (`None`: no such service).
    pub cable: Option<WiredSignIn>,
    /// `vpn.state` (`None`: no such service).
    pub vpn: Option<VpnState>,
    /// Sharing the internet.
    pub share: ShareView,
    /// The file being chosen: its ticket, and for what.
    pub picking: Option<(String, Picking)>,
}

impl NetMore {
    /// The networks a rule can be made for, each once: the cables that are in, the Wi-Fi network in
    /// use, the saved ones, every one a rule names, and the VPN where a tunnel is saved.
    pub fn networks(&self, net: Option<&NetState>, known: &[String]) -> Vec<NetworkId> {
        let up = |s: LinkState| matches!(s, LinkState::Connected | LinkState::Connecting);
        let cables = net.iter().flat_map(|n| &n.ethernet).filter(|l| up(l.state));
        let cables = cables.map(|l| NetworkId::Wired(l.name.clone()));
        let in_use = net.and_then(|n| n.ssid.as_ref());
        let wifi = in_use.into_iter().chain(known).cloned().map(NetworkId::Wifi);
        let ruled = self.rules.iter().flatten().map(|r| r.network.clone());
        let of_apps = self.apps.iter().flat_map(|a| &a.rules);
        let of_apps = of_apps.flat_map(|r| match &r.networks {
            AppNetworks::Only(list) => list.clone(),
            _ => Vec::new(),
        });
        let tunnel = self.vpn.as_ref().is_some_and(|v| !v.profiles.is_empty());
        let tunnel = tunnel.then_some(NetworkId::Vpn);
        let mut out: Vec<NetworkId> = Vec::new();
        for network in cables.chain(wifi).chain(ruled).chain(of_apps).chain(tunnel) {
            if !out.contains(&network) {
                out.push(network);
            }
        }
        // the VPN goes over the others: last
        out.sort_by_key(|n| *n == NetworkId::Vpn);
        out
    }

    /// Which of `networks` is shown.
    pub fn shown(&self, networks: &[NetworkId]) -> usize {
        let chosen = self.chosen.as_ref();
        chosen
            .and_then(|c| networks.iter().position(|n| n == c))
            .unwrap_or(0)
    }

    /// The rule of `network`: the person's, or the automatic one.
    pub fn rule(&self, network: &NetworkId) -> NetworkRule {
        let own = self.rules.iter().flatten().find(|r| r.network == *network);
        own.cloned()
            .unwrap_or_else(|| NetworkRule::automatic(network.clone()))
    }

    /// The networks `app` may use; `None` where nothing holds an app to them.
    pub fn of_app(&self, app: &str) -> Option<AppNetworks> {
        let apps = self.apps.as_ref().filter(|a| a.enforced)?;
        let own = apps.rules.iter().find(|r| r.app == app);
        Some(own.map(|r| r.networks.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::net::{AppRule, NetLink, NetworkRole};
    use ultar_bus::messages::vpn::VpnProfile;

    #[test]
    fn every_network_is_offered_once_and_the_vpn_last() {
        let link = |name: &str, state| NetLink {
            name: name.into(),
            state,
            ..NetLink::default()
        };
        let net = NetState {
            ethernet: vec![
                link("eth0", LinkState::NoCarrier),
                link("eth1", LinkState::Connected),
            ],
            ssid: Some("Home".into()),
            ..NetState::default()
        };
        let wifi = |name: &str| NetworkId::Wifi(name.into());
        let ruled = NetworkRule {
            role: NetworkRole::LocalOnly,
            ..NetworkRule::automatic(NetworkId::Wired("eth7".into()))
        };
        let view = NetMore {
            rules: Some(vec![ruled.clone(), NetworkRule::automatic(NetworkId::Vpn)]),
            apps: Some(AppRulesReply {
                rules: vec![AppRule {
                    app: "photos".into(),
                    networks: AppNetworks::Only(vec![wifi("Office"), wifi("Home")]),
                }],
                enforced: true,
            }),
            ..NetMore::default()
        };
        let known = ["Home".to_owned(), "Phone".to_owned()];
        let networks = view.networks(Some(&net), &known);
        let cable = |name: &str| NetworkId::Wired(name.into());
        let expected = [
            cable("eth1"),
            wifi("Home"),
            wifi("Phone"),
            cable("eth7"),
            wifi("Office"),
            NetworkId::Vpn,
        ];
        assert_eq!(networks, expected, "a cable that is not in has no rule yet");
        assert_eq!(view.rule(&cable("eth7")), ruled);
        assert_eq!(view.rule(&cable("eth1")).role, NetworkRole::Auto);
        let chosen = NetMore {
            chosen: Some(cable("eth7")),
            ..view.clone()
        };
        assert_eq!((view.shown(&networks), chosen.shown(&networks)), (0, 3));

        // an app without a rule uses every network; a kernel that does not hold it offers none
        assert!(matches!(view.of_app("photos"), Some(AppNetworks::Only(_))));
        assert_eq!(view.of_app("notes"), Some(AppNetworks::Any));
        let mut loose = view;
        loose.apps.as_mut().unwrap().enforced = false;
        assert_eq!(loose.of_app("photos"), None);
    }

    #[test]
    fn the_vpn_is_offered_by_its_tunnel_and_nothing_without_a_network() {
        let tunnel = VpnProfile {
            name: "office".into(),
            endpoint: "vpn.example:51820".into(),
            addresses: Vec::new(),
            full_tunnel: true,
        };
        let vpn = VpnState {
            profiles: vec![tunnel],
            ..VpnState::default()
        };
        let alone = NetMore {
            vpn: Some(vpn),
            ..NetMore::default()
        };
        assert_eq!(alone.networks(None, &[]), [NetworkId::Vpn]);
        assert!(NetMore::default().networks(None, &[]).is_empty());
    }
}
