//! The network service beside the connection itself, the VPN service, for Settings › Network and
//! Apps: the rules per network and per app (OFFEN-PLAN 8.2b), the sign-in of a Wi-Fi network or a
//! cable (802.1X, 8.5), the tunnels, sharing the internet (8.1). Over the bus ([`BusNet`]) and for
//! tests ([`FakeNet`], `net_fake.rs`). A password or a key goes from its field or file into the
//! one call as a [`Secret`].

use super::asking::Asking;
use super::bus::{call, Retained, CALL_TIMEOUT, SLOW_TIMEOUT};
use super::{PortError, PortResult};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    AppRule, AppRules, AppRulesReply, Hotspot, HotspotPassword, JoinSignIn, JoinSignInReply,
    NetworkRule, Rules, SetAppRule, SetHotspot, SetRule, SetWiredSignIn, SignIn, WiredSignIn,
};
use ultar_bus::messages::vpn::{self, ImportOutcome, VpnOutcome, VpnState};
use ultar_bus::{Client, Text};

#[path = "net_fake.rs"]
mod fake;
pub use fake::{FakeNet, NetWorld};

/// What Settings asks for beside the connection itself.
pub trait NetPort {
    /// `net.rules`: the networks with a rule of their own.
    fn rules(&mut self) -> PortResult<Vec<NetworkRule>>;
    /// `net.set_rule`.
    fn set_rule(&mut self, rule: NetworkRule) -> PortResult<()>;
    /// `net.app_rules`: the apps with a rule of their own.
    fn app_rules(&mut self) -> PortResult<AppRulesReply>;
    /// `net.set_app_rule`.
    fn set_app_rule(&mut self, rule: AppRule) -> PortResult<()>;
    /// Starts joining a Wi-Fi network that asks for a sign-in (up to half a minute; the window
    /// stays usable): the answer comes from [`NetPort::sign_in_answer`].
    fn begin_sign_in(&mut self, join: JoinSignIn) -> PortResult<()>;
    /// The answer, once it is there.
    fn sign_in_answer(&mut self) -> Option<PortResult<JoinSignInReply>>;
    /// `net.wired_sign_in`: where the sign-in at a cable is.
    fn cable(&mut self) -> PortResult<WiredSignIn>;
    /// `net.set_wired_sign_in` (`None`: none).
    fn set_cable(&mut self, sign_in: Option<SignIn>) -> PortResult<()>;
    /// `vpn.state`.
    fn vpn(&mut self) -> PortResult<VpnState>;
    /// `vpn.import`: a tunnel from the text of its file.
    fn vpn_import(&mut self, name: &str, config: Secret) -> PortResult<ImportOutcome>;
    /// `vpn.set`: tunnel `name` on or off.
    fn vpn_set(&mut self, name: &str, on: bool) -> PortResult<()>;
    /// `vpn.remove`.
    fn vpn_remove(&mut self, name: &str) -> PortResult<()>;
    /// `net.hotspot`.
    fn hotspot(&mut self) -> PortResult<Hotspot>;
    /// `net.set_hotspot`.
    fn set_hotspot(&mut self, set: SetHotspot) -> PortResult<()>;
    /// `net.hotspot_password`: what a guest types (`None`: none was ever set).
    fn hotspot_password(&mut self) -> PortResult<Option<Secret>>;
}

/// The services over the bus.
pub struct BusNet {
    client: Client,
    sign_in: Asking<JoinSignInReply>,
    cable: Retained<WiredSignIn>,
    vpn: Retained<VpnState>,
    hotspot: Retained<Hotspot>,
}

impl BusNet {
    /// Calls the services over `client`.
    pub fn new(client: Client) -> BusNet {
        BusNet {
            sign_in: Asking::default(),
            cable: Retained::new(&client),
            vpn: Retained::new(&client),
            hotspot: Retained::new(&client),
            client,
        }
    }

    fn vpn_done(reply: vpn::VpnReply) -> PortResult<()> {
        match reply.outcome {
            VpnOutcome::Done => Ok(()),
            VpnOutcome::Unavailable => Err(PortError::Unavailable),
            VpnOutcome::NotFound => {
                let gone = Text::key("app.settings.net.vpn.gone");
                Err(PortError::Refused(gone))
            }
            VpnOutcome::Failed => Err(PortError::Failed),
        }
    }
}

impl std::fmt::Debug for BusNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusNet")
    }
}

impl NetPort for BusNet {
    fn rules(&mut self) -> PortResult<Vec<NetworkRule>> {
        Ok(call(&self.client, &Rules {}, CALL_TIMEOUT)?.rules)
    }

    fn set_rule(&mut self, rule: NetworkRule) -> PortResult<()> {
        super::connect::net_done(call(&self.client, &SetRule { rule }, CALL_TIMEOUT)?)
    }

    fn app_rules(&mut self) -> PortResult<AppRulesReply> {
        call(&self.client, &AppRules {}, CALL_TIMEOUT)
    }

    fn set_app_rule(&mut self, rule: AppRule) -> PortResult<()> {
        super::connect::net_done(call(&self.client, &SetAppRule { rule }, CALL_TIMEOUT)?)
    }

    fn begin_sign_in(&mut self, join: JoinSignIn) -> PortResult<()> {
        if self.sign_in.busy() {
            return Err(PortError::Refused(Text::key("app.settings.wifi.join.busy")));
        }
        let client = self.client.clone();
        self.sign_in
            .begin("wifi-sign-in", move || call(&client, &join, SLOW_TIMEOUT))
    }

    fn sign_in_answer(&mut self) -> Option<PortResult<JoinSignInReply>> {
        self.sign_in.answer()
    }

    fn cable(&mut self) -> PortResult<WiredSignIn> {
        self.cable.get()
    }

    fn set_cable(&mut self, sign_in: Option<SignIn>) -> PortResult<()> {
        let set = SetWiredSignIn { sign_in };
        super::connect::net_done(call(&self.client, &set, CALL_TIMEOUT)?)
    }

    fn vpn(&mut self) -> PortResult<VpnState> {
        self.vpn.get()
    }

    fn vpn_import(&mut self, name: &str, config: Secret) -> PortResult<ImportOutcome> {
        let import = vpn::Import {
            name: name.to_owned(),
            config,
        };
        Ok(call(&self.client, &import, CALL_TIMEOUT)?.outcome)
    }

    fn vpn_set(&mut self, name: &str, on: bool) -> PortResult<()> {
        let set = vpn::SetVpn {
            on,
            name: Some(name.to_owned()),
        };
        Self::vpn_done(call(&self.client, &set, SLOW_TIMEOUT)?)
    }

    fn vpn_remove(&mut self, name: &str) -> PortResult<()> {
        let remove = vpn::RemoveVpn {
            name: name.to_owned(),
        };
        Self::vpn_done(call(&self.client, &remove, SLOW_TIMEOUT)?)
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        self.hotspot.get()
    }

    fn set_hotspot(&mut self, set: SetHotspot) -> PortResult<()> {
        super::connect::net_done(call(&self.client, &set, SLOW_TIMEOUT)?)
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        Ok(call(&self.client, &HotspotPassword {}, CALL_TIMEOUT)?.password)
    }
}
