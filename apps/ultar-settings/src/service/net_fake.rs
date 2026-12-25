//! The network service of the tests beside the connection itself: it keeps its data in the shared
//! world, logs every change (never a password or a key) and answers as the real one would.

use super::{NetPort, PortError, PortResult};
use crate::service::fake::Shared;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    AppNetworks, AppRule, AppRulesReply, Hotspot, HotspotPhase, JoinOutcome, JoinSignIn,
    JoinSignInReply, NetworkRule, SetHotspot, SignIn, SignInPhase, WiredSignIn,
};
use ultar_bus::messages::vpn::{ConfProblem, ImportOutcome, VpnProfile, VpnState, VpnStatus};

/// The network service of the tests.
#[derive(Debug, Clone)]
pub struct FakeNet(pub Shared);

/// What it holds (`None` each: no such service).
#[derive(Debug, Clone, Default)]
pub struct NetWorld {
    /// `net.rules`.
    pub rules: Option<Vec<NetworkRule>>,
    /// `net.app_rules`.
    pub apps: Option<AppRulesReply>,
    /// The sign-ins it was asked for, with their secrets.
    pub sign_ins: Vec<(Option<String>, SignIn, bool)>,
    /// What it answers the next ones (`None`: connected).
    pub sign_in_answer: Option<JoinSignInReply>,
    /// An answer waits until this is `false` again.
    pub sign_in_slow: bool,
    /// `net.wired_sign_in`.
    pub cable: Option<WiredSignIn>,
    /// `vpn.state`.
    pub vpn: Option<VpnState>,
    /// `net.hotspot`.
    pub hotspot: Option<Hotspot>,
    /// What a guest types.
    pub password: Option<Secret>,
}

impl FakeNet {
    fn change(&self, what: String) -> PortResult<()> {
        let mut w = self.0.borrow_mut();
        w.log.push(what);
        match w.refuse.take() {
            Some(reason) => Err(PortError::Refused(reason)),
            None => Ok(()),
        }
    }

    fn with<T>(&self, get: impl FnOnce(&mut NetWorld) -> Option<T>) -> PortResult<T> {
        get(&mut self.0.borrow_mut().system.connect.rules.net).ok_or(PortError::Unavailable)
    }
}

impl NetPort for FakeNet {
    fn rules(&mut self) -> PortResult<Vec<NetworkRule>> {
        self.with(|n| n.rules.clone())
    }

    fn set_rule(&mut self, rule: NetworkRule) -> PortResult<()> {
        self.change(format!("net.set_rule {rule:?}"))?;
        self.with(|n| {
            let rules = n.rules.as_mut()?;
            rules.retain(|r| r.network != rule.network);
            if rule != NetworkRule::automatic(rule.network.clone()) {
                rules.push(rule);
            }
            Some(())
        })
    }

    fn app_rules(&mut self) -> PortResult<AppRulesReply> {
        self.with(|n| n.apps.clone())
    }

    fn set_app_rule(&mut self, rule: AppRule) -> PortResult<()> {
        self.change(format!("net.set_app_rule {} {:?}", rule.app, rule.networks))?;
        self.with(|n| {
            let rules = &mut n.apps.as_mut()?.rules;
            rules.retain(|r| r.app != rule.app);
            if rule.networks != AppNetworks::Any {
                rules.push(rule);
            }
            Some(())
        })
    }

    fn begin_sign_in(&mut self, join: JoinSignIn) -> PortResult<()> {
        self.change(format!("net.join_sign_in {} {}", join.ssid, join.sign_in.identity))?;
        self.with(|n| {
            n.sign_ins.push((Some(join.ssid), join.sign_in, join.remember));
            Some(())
        })
    }

    fn sign_in_answer(&mut self) -> Option<PortResult<JoinSignInReply>> {
        let mut w = self.0.borrow_mut();
        let net = &mut w.system.connect.rules.net;
        let ssid = net.sign_ins.last()?.0.clone()?;
        if net.sign_in_slow {
            return None;
        }
        let connected = JoinSignInReply {
            outcome: JoinOutcome::Connected,
            problem: None,
        };
        let reply = net.sign_in_answer.unwrap_or(connected);
        if reply.outcome == JoinOutcome::Connected {
            if let Some(state) = w.net.as_mut() {
                state.ssid = Some(ssid);
            }
        }
        Some(Ok(reply))
    }

    fn cable(&mut self) -> PortResult<WiredSignIn> {
        self.with(|n| n.cable.clone())
    }

    fn set_cable(&mut self, sign_in: Option<SignIn>) -> PortResult<()> {
        let who = sign_in.as_ref().map(|s| s.identity.clone());
        self.change(format!("net.set_wired_sign_in {who:?}"))?;
        self.with(|n| {
            let on = sign_in.is_some();
            n.cable = Some(WiredSignIn {
                phase: if on { SignInPhase::Waiting } else { SignInPhase::Off },
                method: sign_in.as_ref().map(|s| s.method),
                identity: who,
                ..WiredSignIn::default()
            });
            n.sign_ins.extend(sign_in.map(|s| (None, s, true)));
            Some(())
        })
    }

    fn vpn(&mut self) -> PortResult<VpnState> {
        self.with(|n| n.vpn.clone())
    }

    fn vpn_import(&mut self, name: &str, config: Secret) -> PortResult<ImportOutcome> {
        self.change(format!("vpn.import {name}"))?;
        self.with(|n| {
            let profiles = &mut n.vpn.as_mut()?.profiles;
            if profiles.iter().any(|p| p.name == name) {
                return Some(ImportOutcome::Exists);
            }
            if !config.expose().contains("[Interface]") {
                let problem = ConfProblem::Syntax;
                return Some(ImportOutcome::Invalid { problem, line: 1 });
            }
            profiles.push(VpnProfile {
                name: name.to_owned(),
                endpoint: "vpn.example:51820".into(),
                addresses: vec!["10.8.0.2/32".into()],
                full_tunnel: true,
            });
            Some(ImportOutcome::Done)
        })
    }

    fn vpn_set(&mut self, name: &str, on: bool) -> PortResult<()> {
        self.change(format!("vpn.set {name} {on}"))?;
        self.with(|n| {
            let vpn = n.vpn.as_mut()?;
            vpn.active = on.then(|| name.to_owned());
            vpn.status = if on { VpnStatus::Connecting } else { VpnStatus::Off };
            Some(())
        })
    }

    fn vpn_remove(&mut self, name: &str) -> PortResult<()> {
        self.change(format!("vpn.remove {name}"))?;
        self.with(|n| {
            n.vpn.as_mut()?.profiles.retain(|p| p.name != name);
            Some(())
        })
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        self.with(|n| n.hotspot.clone())
    }

    fn set_hotspot(&mut self, set: SetHotspot) -> PortResult<()> {
        self.change(format!("net.set_hotspot {} {:?}", set.on, set.settings))?;
        self.with(|n| {
            let hotspot = n.hotspot.as_mut()?;
            hotspot.phase = if set.on { HotspotPhase::On } else { HotspotPhase::Off };
            if let Some(settings) = set.settings {
                hotspot.settings = settings;
            }
            if set.password.is_some() {
                n.password = set.password;
            }
            Some(())
        })
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        self.with(|n| n.hotspot.is_some().then(|| n.password.clone()))
    }
}
