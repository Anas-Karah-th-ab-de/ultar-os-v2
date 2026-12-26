//! The fake network and sound services: every change is logged (`service.method args`,
//! never a password) and changes the shared world the way the real service would report it.

use super::{AudioCall, ConnectPort, FakeConnect, JoinCall, NetCall};
use crate::service::{PortError, PortResult};
use ultar_bus::messages::audio::{
    AppOutput, AppVolume, InputsReply, Output, OutputsReply, RoutesReply,
};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    AddressMethod, Hotspot, HotspotPhase, Ipv4Config, Ipv4Trial, Ipv6Address, Ipv6Config,
    Ipv6Origin, Ipv6State, JoinOutcome, LinkState, NetworkInfo, SavedNetwork, SetHotspot,
};

impl FakeConnect {
    /// The output the person chose; empty: nobody chooses any more.
    fn choose_output(&self, id: String) {
        let mut w = self.0.borrow_mut();
        w.system.connect.rules.output_automatic = id.is_empty();
        if id.is_empty() {
            return;
        }
        let outputs = w.system.connect.outputs.as_deref_mut().unwrap_or_default();
        Self::pick(outputs, &id);
        let name = outputs.iter().find(|o| o.active).map(|o| o.name.clone());
        if let Some(a) = w.audio.as_mut() {
            a.output_id = Some(id);
            a.output = name.unwrap_or_default();
        }
    }

    /// Logs a change; refused when the world says so.
    fn change(&self, what: String) -> PortResult<()> {
        let mut w = self.0.borrow_mut();
        w.log.push(what);
        match w.refuse.take() {
            Some(reason) => Err(PortError::Refused(reason)),
            None => Ok(()),
        }
    }

    /// The network `ssid` is the connected one now (`None`: none).
    fn connect_to(&self, ssid: Option<&str>) {
        let mut w = self.0.borrow_mut();
        if let Some(n) = w.net.as_mut() {
            n.ssid = ssid.map(str::to_owned);
            if let Some(l) = n.wifi_link.as_mut() {
                l.state = match ssid {
                    Some(_) => LinkState::Connected,
                    None => LinkState::NoCarrier,
                };
            }
        }
        for n in w.system.connect.networks.iter_mut().flatten() {
            n.connected = Some(n.ssid.as_str()) == ssid;
        }
    }

    fn pick(list: &mut [Output], id: &str) {
        for o in list {
            o.active = o.id == id;
        }
    }
}

impl FakeConnect {
    /// The changes added for Settings, as the network service would report them.
    fn more_net(&self, c: NetCall) -> PortResult<()> {
        match c {
            NetCall::AutoConnect(ssid, on) => {
                self.change(format!("net.set_auto_connect {ssid} {on}"))?;
                let manual = &mut self.0.borrow_mut().system.connect.manual;
                manual.retain(|s| *s != ssid);
                if !on {
                    manual.push(ssid);
                }
            }
            NetCall::Airplane(on) => {
                self.change(format!("net.set_airplane {on}"))?;
                if let Some(n) = self.0.borrow_mut().net.as_mut() {
                    n.airplane = on;
                    n.wifi_on = !on;
                }
            }
            NetCall::TryIpv4(interface, config) => self.try_ipv4(interface, config)?,
            NetCall::KeepIpv4(interface) => {
                self.change(format!("net.keep_ipv4 {interface}"))?;
                self.0.borrow_mut().system.connect.trial = Some(Ipv4Trial::default());
            }
            NetCall::RevertIpv4(interface) => {
                self.change(format!("net.revert_ipv4 {interface}"))?;
                self.end_trial(&interface);
            }
            NetCall::Ipv6(interface, config) => self.set_ipv6(interface, config)?,
            NetCall::Hotspot(set) => self.set_hotspot(*set)?,
            _ => return Err(PortError::Failed),
        }
        Ok(())
    }

    fn set_hotspot(&self, set: SetHotspot) -> PortResult<()> {
        let SetHotspot {
            on,
            settings,
            password,
        } = set;
        let named = settings.clone().unwrap_or_default();
        let on_card = named.interface.unwrap_or_default();
        let secret = if password.is_some() {
            " new password"
        } else {
            ""
        };
        self.change(format!(
            "net.set_hotspot {on} {on_card} {:?} {:?} lan={} start={}{secret}",
            named.ssid, named.band, named.lan, named.at_start
        ))?;
        let rules = &mut self.0.borrow_mut().system.connect.rules;
        rules.hotspot_password = password.or(rules.hotspot_password.take());
        if let Some(h) = rules.hotspot.as_mut() {
            h.settings = settings.unwrap_or_else(|| h.settings.clone());
            h.phase = [HotspotPhase::Off, HotspotPhase::Starting][usize::from(on)];
            h.problem = None;
        }
        Ok(())
    }

    fn set_ipv6(&self, interface: String, config: Ipv6Config) -> PortResult<()> {
        self.change(format!("net.set_ipv6 {interface} {config:?}"))?;
        let mut w = self.0.borrow_mut();
        let state = w.system.connect.rules.ipv6.as_mut();
        let links = state.map(|s| s.links.iter_mut()).into_iter().flatten();
        for l in links.filter(|l| l.interface == interface) {
            l.fixed = matches!(config, Ipv6Config::Static { .. });
            l.addresses.retain(|a| a.origin != Ipv6Origin::Static);
            if let Ipv6Config::Static { address, .. } = &config {
                let fixed = Ipv6Address {
                    address: address.clone(),
                    origin: Ipv6Origin::Static,
                    duplicate: false,
                };
                l.addresses.insert(0, fixed);
            }
        }
        Ok(())
    }

    fn try_ipv4(&self, interface: String, config: Ipv4Config) -> PortResult<()> {
        let what = match &config {
            Ipv4Config::Static {
                address,
                gateway,
                dns,
            } => {
                let router = gateway.as_deref().unwrap_or("-");
                format!("static {address} {router} {}", dns.join(","))
            }
            other => format!("{other:?}").to_lowercase(),
        };
        self.change(format!("net.try_ipv4 {interface} {what}"))?;
        let mut w = self.0.borrow_mut();
        let link = w
            .net
            .as_mut()
            .and_then(|n| n.ethernet.iter_mut().find(|l| l.name == interface));
        if let (
            Some(l),
            Ipv4Config::Static {
                address,
                gateway,
                dns,
            },
        ) = (link, config)
        {
            l.method = AddressMethod::Static;
            l.address = Some(address);
            l.gateway = gateway;
            l.dns = dns;
        }
        w.system.connect.trial = Some(Ipv4Trial {
            interface: Some(interface),
            reverted: false,
        });
        Ok(())
    }

    /// The trial of `interface` taken back: DHCP again (the fake's previous setting).
    pub fn end_trial(&self, interface: &str) {
        let mut w = self.0.borrow_mut();
        let link = w
            .net
            .as_mut()
            .and_then(|n| n.ethernet.iter_mut().find(|l| l.name == interface));
        if let Some(l) = link {
            l.method = AddressMethod::Dhcp;
        }
        w.system.connect.trial = Some(Ipv4Trial {
            interface: None,
            reverted: true,
        });
    }
}

impl ConnectPort for FakeConnect {
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>> {
        let w = self.0.borrow();
        if w.system.connect.searching {
            return Ok(None);
        }
        w.system
            .connect
            .networks
            .clone()
            .map(Some)
            .ok_or(PortError::Unavailable)
    }

    fn known(&mut self) -> PortResult<Vec<String>> {
        let w = self.0.borrow();
        w.system.connect.known.clone().ok_or(PortError::Unavailable)
    }

    fn saved(&mut self) -> PortResult<Vec<SavedNetwork>> {
        let w = self.0.borrow();
        let c = &w.system.connect;
        let known = c.known.clone().ok_or(PortError::Unavailable)?;
        let saved = known.into_iter().map(|ssid| SavedNetwork {
            auto_connect: !c.manual.contains(&ssid),
            hidden: false,
            ssid,
        });
        Ok(saved.collect())
    }

    fn begin_join(&mut self, j: JoinCall) -> PortResult<()> {
        let given = if j.secret.is_some() { "yes" } else { "no" };
        let (ssid, remember) = (&j.ssid, j.remember);
        let call = match j.hidden {
            Some(sec) => {
                format!("net.join_hidden {ssid} {sec:?} password={given} remember={remember}")
            }
            None => format!("net.join {ssid} password={given} remember={remember}"),
        };
        self.change(call)?;
        let entry = (j.ssid, j.secret, j.remember, j.hidden);
        let mut w = self.0.borrow_mut();
        w.system.connect.joins.push(entry.clone());
        w.system.connect.join_waiting = Some(entry);
        Ok(())
    }

    fn join_answer(&mut self) -> Option<PortResult<JoinOutcome>> {
        let (ssid, remember) = {
            let mut w = self.0.borrow_mut();
            if w.system.connect.join_running {
                return None;
            }
            let (ssid, _, remember, _) = w.system.connect.join_waiting.take()?;
            (ssid, remember)
        };
        let answer = (self.0.borrow().system.connect.join_answer).unwrap_or(JoinOutcome::Connected);
        if answer == JoinOutcome::Connected {
            self.connect_to(Some(&ssid));
            let mut w = self.0.borrow_mut();
            let known = w.system.connect.known.get_or_insert_with(Vec::new);
            if remember && !known.contains(&ssid) {
                known.insert(0, ssid);
            }
        }
        Some(Ok(answer))
    }

    fn ipv4_trial(&mut self) -> PortResult<Ipv4Trial> {
        (self.0.borrow().system.connect.trial.clone()).ok_or(PortError::Unavailable)
    }

    fn app_streams(&mut self) -> PortResult<Vec<AppVolume>> {
        (self.0.borrow().system.connect.app_streams.clone()).ok_or(PortError::Unavailable)
    }

    fn ipv6(&mut self) -> PortResult<Ipv6State> {
        let state = self.0.borrow().system.connect.rules.ipv6.clone();
        state.ok_or(PortError::Unavailable)
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        let state = self.0.borrow().system.connect.rules.hotspot.clone();
        state.ok_or(PortError::Unavailable)
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        self.change("net.hotspot_password".into())?;
        Ok(self
            .0
            .borrow()
            .system
            .connect
            .rules
            .hotspot_password
            .clone())
    }

    fn sound_routes(&mut self) -> PortResult<RoutesReply> {
        let routes = self.0.borrow().system.connect.rules.sound.clone();
        routes.ok_or(PortError::Unavailable)
    }

    fn level(&mut self, watch: bool) -> Option<u8> {
        let mut w = self.0.borrow_mut();
        w.system.connect.level.1 = watch;
        w.system.connect.level.0.filter(|_| watch)
    }

    fn change_net(&mut self, c: NetCall) -> PortResult<()> {
        match c {
            NetCall::SetWifi(on) => {
                self.change(format!("net.set_wifi {on}"))?;
                if let Some(n) = self.0.borrow_mut().net.as_mut() {
                    n.wifi_on = on;
                }
            }
            NetCall::Disconnect => {
                self.change("net.disconnect".into())?;
                self.connect_to(None);
            }
            NetCall::Forget(ssid) => {
                self.change(format!("net.forget {ssid}"))?;
                let mut w = self.0.borrow_mut();
                w.system
                    .connect
                    .known
                    .iter_mut()
                    .for_each(|k| k.retain(|s| *s != ssid));
                for n in w.system.connect.networks.iter_mut().flatten() {
                    n.known &= n.ssid != ssid;
                }
            }
            NetCall::Renew(interface) => self.change(format!("net.set_ipv4 {interface} renew"))?,
            other => self.more_net(other)?,
        }
        Ok(())
    }

    fn sound_outputs(&mut self) -> PortResult<OutputsReply> {
        let w = self.0.borrow();
        let outputs = w.system.connect.outputs.clone();
        Ok(OutputsReply {
            outputs: outputs.ok_or(PortError::Unavailable)?,
            automatic: w.system.connect.rules.output_automatic,
        })
    }

    fn microphones(&mut self) -> PortResult<InputsReply> {
        let inputs = self.0.borrow().system.connect.inputs.clone();
        inputs.ok_or(PortError::Unavailable)
    }

    fn change_audio(&mut self, c: AudioCall) -> PortResult<()> {
        match c {
            AudioCall::Volume(p) => {
                self.change(format!("audio.set_volume {p}"))?;
                if let Some(a) = self.0.borrow_mut().audio.as_mut() {
                    a.volume_percent = p;
                }
            }
            AudioCall::Mute(on) => {
                self.change(format!("audio.set_mute {on}"))?;
                if let Some(a) = self.0.borrow_mut().audio.as_mut() {
                    a.muted = on;
                }
            }
            AudioCall::Output(id) => {
                self.change(format!("audio.set_output {id}"))?;
                self.choose_output(id);
            }
            AudioCall::Input(id) => {
                self.change(format!("audio.set_input {id}"))?;
                if let Some(reply) = self.0.borrow_mut().system.connect.inputs.as_mut() {
                    reply.automatic = id.is_empty();
                    if !reply.automatic {
                        Self::pick(&mut reply.inputs, &id);
                    }
                }
            }
            AudioCall::AppVolume(app, percent) => {
                self.change(format!("audio.set_app_volume {app} {percent}"))?;
                let mut w = self.0.borrow_mut();
                for a in w.system.connect.app_streams.iter_mut().flatten() {
                    if a.app == app {
                        a.percent = percent;
                    }
                }
            }
            AudioCall::CallDevice(output, input) => {
                self.change(format!("audio.set_call_device {output:?} {input:?}"))?;
                if let Some(r) = self.0.borrow_mut().system.connect.rules.sound.as_mut() {
                    (r.call_output, r.call_input) = (output, input);
                }
            }
            AudioCall::AppOutput(app, output) => {
                self.change(format!("audio.set_app_output {app} {output:?}"))?;
                if let Some(r) = self.0.borrow_mut().system.connect.rules.sound.as_mut() {
                    r.apps.retain(|a| a.app != app);
                    r.apps
                        .extend(output.map(|output| AppOutput { app, output }));
                }
            }
        }
        Ok(())
    }
}

/// The status port of the test world asks this fake.
impl ConnectPort for crate::service::fake::Fake {
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>> {
        FakeConnect(self.0.clone()).networks()
    }

    fn known(&mut self) -> PortResult<Vec<String>> {
        FakeConnect(self.0.clone()).known()
    }

    fn saved(&mut self) -> PortResult<Vec<SavedNetwork>> {
        FakeConnect(self.0.clone()).saved()
    }

    fn begin_join(&mut self, join: JoinCall) -> PortResult<()> {
        FakeConnect(self.0.clone()).begin_join(join)
    }

    fn join_answer(&mut self) -> Option<PortResult<JoinOutcome>> {
        FakeConnect(self.0.clone()).join_answer()
    }

    fn ipv4_trial(&mut self) -> PortResult<Ipv4Trial> {
        FakeConnect(self.0.clone()).ipv4_trial()
    }

    fn ipv6(&mut self) -> PortResult<Ipv6State> {
        FakeConnect(self.0.clone()).ipv6()
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        FakeConnect(self.0.clone()).hotspot()
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        FakeConnect(self.0.clone()).hotspot_password()
    }

    fn sound_routes(&mut self) -> PortResult<RoutesReply> {
        FakeConnect(self.0.clone()).sound_routes()
    }

    fn app_streams(&mut self) -> PortResult<Vec<AppVolume>> {
        FakeConnect(self.0.clone()).app_streams()
    }

    fn level(&mut self, watch: bool) -> Option<u8> {
        FakeConnect(self.0.clone()).level(watch)
    }

    fn change_net(&mut self, call: NetCall) -> PortResult<()> {
        FakeConnect(self.0.clone()).change_net(call)
    }

    fn sound_outputs(&mut self) -> PortResult<OutputsReply> {
        FakeConnect(self.0.clone()).sound_outputs()
    }

    fn microphones(&mut self) -> PortResult<InputsReply> {
        FakeConnect(self.0.clone()).microphones()
    }

    fn change_audio(&mut self, call: AudioCall) -> PortResult<()> {
        FakeConnect(self.0.clone()).change_audio(call)
    }
}
