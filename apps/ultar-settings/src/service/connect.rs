//! The changes asked of the network and sound services from their pages (Settings › Wi-Fi,
//! Network, Sound): part of the status port ([`super::StatusPort`] requires it), over the
//! bus ([`BusConnect`], held by the bus status port) and for tests ([`FakeConnect`]).
//! A Wi-Fi password goes from the dialog's field into the one `net.join` call as a
//! [`Secret`]; the fake records that it was given, never its text in the call log.

use super::bus::{call, Retained, CALL_TIMEOUT, SLOW_TIMEOUT};
use super::{PortError, PortResult};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::{self, AppVolume, AudioOutcome, AudioReply, InputLevel};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    self, Hotspot, Ipv4Config, Ipv4Trial, Ipv6Config, Ipv6State, JoinOutcome, NetOutcome, NetReply,
    NetworkInfo, SavedNetwork, WifiSecurity,
};
use ultar_bus::{Client, Text, TypedSubscription};

#[path = "connect_world.rs"]
mod world;
pub use world::{ConnectWorld, FakeConnect};
#[path = "connect_fake.rs"]
mod fake_impl;

/// How often a watch of the microphone's level is renewed (the service's lease is longer).
const LEVEL_RENEW: Duration = Duration::from_secs(3);

/// A change of the network service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetCall {
    /// `net.set_wifi`: the Wi-Fi radio on or off.
    SetWifi(bool),
    /// `net.disconnect`: leave the Wi-Fi network.
    Disconnect,
    /// `net.forget`: remove a saved network.
    Forget(String),
    /// `net.set_ipv4 … Renew`: ask the DHCP server of a wired interface again.
    Renew(String),
    /// `net.set_auto_connect`: join a saved network automatically, or not.
    AutoConnect(String, bool),
    /// `net.set_airplane`: every radio off, or back.
    Airplane(bool),
    /// `net.try_ipv4`: a configuration on trial (taken back after 15 s unless kept).
    TryIpv4(String, Ipv4Config),
    /// `net.keep_ipv4`: keep the configuration on trial.
    KeepIpv4(String),
    /// `net.revert_ipv4`: take it back now.
    RevertIpv4(String),
    /// `net.set_ipv6`: a fixed IPv6 address for a wired interface, or automatic.
    Ipv6(String, Ipv6Config),
    /// `net.set_hotspot`: sharing the internet, on or off and how it is to be.
    Hotspot(Box<net::SetHotspot>),
}

/// A join asked of the network service (`net.join`, or `net.join_hidden` for a hidden one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinCall {
    /// The network.
    pub ssid: String,
    /// Its password, if any (only in this call).
    pub secret: Option<Secret>,
    /// Save it.
    pub remember: bool,
    /// A hidden network of this security (probed for by name).
    pub hidden: Option<WifiSecurity>,
}

/// A change of the sound service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCall {
    /// `audio.set_volume`.
    Volume(u8),
    /// `audio.set_mute`.
    Mute(bool),
    /// `audio.set_output` (id).
    Output(String),
    /// `audio.set_input` (id; empty: the service chooses).
    Input(String),
    /// `audio.set_app_volume` (app id, percent).
    AppVolume(String, u8),
    /// `audio.set_call_device`: output and microphone of calls (`None`: as in use).
    CallDevice(Option<String>, Option<String>),
    /// `audio.set_app_output` (app id, output; `None`: the one in use).
    AppOutput(String, Option<String>),
}

/// What the Wi-Fi, Network and Sound pages ask of their services.
pub trait ConnectPort {
    /// `net.networks`: every access point around. A search takes seconds (about 7 on a
    /// real card): the first call starts it and answers `None`, later calls answer `None`
    /// until the list is there – the page shows that it searches and stays usable.
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>>;
    /// `net.known`: the saved networks.
    fn known(&mut self) -> PortResult<Vec<String>>;
    /// `net.saved`: the saved networks with their choices (a service without the call:
    /// every name of `net.known`, connecting automatically).
    fn saved(&mut self) -> PortResult<Vec<SavedNetwork>> {
        let names = self.known()?;
        let all = names.into_iter().map(|ssid| SavedNetwork {
            ssid,
            auto_connect: true,
            hidden: false,
        });
        Ok(all.collect())
    }
    /// Starts a join (it takes up to half a minute): the answer comes from
    /// [`ConnectPort::join_answer`], the window stays usable meanwhile.
    fn begin_join(&mut self, join: JoinCall) -> PortResult<()>;
    /// The answer of the running join (`None`: still running, or none runs).
    fn join_answer(&mut self) -> Option<PortResult<JoinOutcome>>;
    /// `net.ipv4_trial`: which interface's address waits for "keep".
    fn ipv4_trial(&mut self) -> PortResult<Ipv4Trial> {
        Err(PortError::Unavailable)
    }
    /// `net.ipv6`: whether IPv6 is on, and the addresses of each interface.
    fn ipv6(&mut self) -> PortResult<Ipv6State> {
        Err(PortError::Unavailable)
    }
    /// `net.hotspot`: where sharing the internet stands.
    fn hotspot(&mut self) -> PortResult<Hotspot> {
        Err(PortError::Unavailable)
    }
    /// `net.hotspot_password`: what a guest of the Wi-Fi has to type.
    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        Err(PortError::Unavailable)
    }
    /// `audio.app_streams`: the apps that play now, with their volume.
    fn app_streams(&mut self) -> PortResult<Vec<AppVolume>> {
        Err(PortError::Unavailable)
    }
    /// `audio.routes`: the devices of calls and the outputs of apps.
    fn sound_routes(&mut self) -> PortResult<audio::RoutesReply> {
        Err(PortError::Unavailable)
    }
    /// The microphone's level while `watch` (`audio.watch_level`, renewed now and then;
    /// `false` stops it): the latest `audio.level`, `None` before the first.
    fn level(&mut self, _watch: bool) -> Option<u8> {
        None
    }
    /// A change of the network service.
    fn change_net(&mut self, call: NetCall) -> PortResult<()>;
    /// `audio.outputs`.
    fn sound_outputs(&mut self) -> PortResult<audio::OutputsReply>;
    /// `audio.inputs`.
    fn microphones(&mut self) -> PortResult<audio::InputsReply>;
    /// A change of the sound service.
    fn change_audio(&mut self, call: AudioCall) -> PortResult<()>;
}

/// The network and sound services over the bus.
pub struct BusConnect {
    client: Client,
    /// The answer of the running search (its own thread: the window keeps drawing).
    search: Option<Receiver<PortResult<Vec<NetworkInfo>>>>,
    /// The answer of the running join (its own thread as well).
    join: Option<Receiver<PortResult<JoinOutcome>>>,
    trial: Retained<Ipv4Trial>,
    ipv6: Retained<Ipv6State>,
    hotspot: Retained<Hotspot>,
    level: Option<TypedSubscription<InputLevel>>,
    /// The last level and when the watch was renewed.
    seen_level: (Option<u8>, Option<Instant>),
}

impl BusConnect {
    /// Calls the services over `client`.
    pub fn new(client: Client) -> BusConnect {
        BusConnect {
            trial: Retained::new(&client),
            ipv6: Retained::new(&client),
            hotspot: Retained::new(&client),
            level: client.subscribe::<InputLevel>().ok(),
            client,
            search: None,
            join: None,
            seen_level: (None, None),
        }
    }
}

fn join_now(client: &Client, j: JoinCall) -> PortResult<JoinOutcome> {
    let reply = match j.hidden {
        Some(security) => {
            let hidden = net::JoinHidden {
                ssid: j.ssid,
                security,
                secret: j.secret,
                remember: j.remember,
            };
            call(client, &hidden, SLOW_TIMEOUT)?
        }
        None => {
            let join = net::Join {
                ssid: j.ssid,
                secret: j.secret,
                remember: j.remember,
            };
            call(client, &join, SLOW_TIMEOUT)?
        }
    };
    Ok(reply.outcome)
}

/// Takes the answer of a call running on its own thread (`None`: still running).
fn answer_of<T>(slot: &mut Option<Receiver<PortResult<T>>>) -> Option<PortResult<T>> {
    let answer = match slot.as_ref()?.try_recv() {
        Ok(answer) => answer,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err(PortError::Failed),
    };
    *slot = None;
    Some(answer)
}

fn search(client: &Client) -> PortResult<Vec<NetworkInfo>> {
    let r = call(client, &net::Networks {}, SLOW_TIMEOUT)?;
    match r.outcome {
        NetOutcome::Done => Ok(r.networks),
        other => net_done(NetReply { outcome: other }).map(|()| Vec::new()),
    }
}

impl std::fmt::Debug for BusConnect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusConnect")
    }
}

pub(super) fn net_done(reply: NetReply) -> PortResult<()> {
    match reply.outcome {
        NetOutcome::Done => Ok(()),
        NetOutcome::NoDevice => Err(PortError::Unavailable),
        NetOutcome::SwitchOff => Err(PortError::Refused(Text::key(
            "app.settings.wifi.error.switch_off",
        ))),
        NetOutcome::Unsupported | NetOutcome::Failed => Err(PortError::Failed),
    }
}

fn audio_done(reply: AudioReply) -> PortResult<()> {
    match reply.outcome {
        AudioOutcome::Done => Ok(()),
        AudioOutcome::NoDevice => Err(PortError::Unavailable),
        _ => Err(PortError::Failed),
    }
}

impl ConnectPort for BusConnect {
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>> {
        if self.search.is_some() {
            return answer_of(&mut self.search).map_or(Ok(None), |a| a.map(Some));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let client = self.client.clone();
        std::thread::Builder::new()
            .name("wifi-search".into())
            .spawn(move || {
                let _ = tx.send(search(&client));
            })
            .map_err(|_| PortError::Failed)?;
        self.search = Some(rx);
        Ok(None)
    }

    fn known(&mut self) -> PortResult<Vec<String>> {
        Ok(call(&self.client, &net::Known {}, CALL_TIMEOUT)?.ssids)
    }

    fn saved(&mut self) -> PortResult<Vec<SavedNetwork>> {
        match call(&self.client, &net::Saved {}, CALL_TIMEOUT) {
            Ok(r) => Ok(r.networks),
            // a service of the release before: the names only
            Err(_) => Ok(self.known()?.into_iter().map(saved_name).collect()),
        }
    }

    fn begin_join(&mut self, j: JoinCall) -> PortResult<()> {
        if self.join.is_some() {
            return Err(PortError::Refused(Text::key("app.settings.wifi.join.busy")));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let client = self.client.clone();
        std::thread::Builder::new()
            .name("wifi-join".into())
            .spawn(move || {
                let _ = tx.send(join_now(&client, j));
            })
            .map_err(|_| PortError::Failed)?;
        self.join = Some(rx);
        Ok(())
    }

    fn join_answer(&mut self) -> Option<PortResult<JoinOutcome>> {
        answer_of(&mut self.join)
    }

    fn ipv4_trial(&mut self) -> PortResult<Ipv4Trial> {
        self.trial.get()
    }

    fn ipv6(&mut self) -> PortResult<Ipv6State> {
        self.ipv6.get()
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        self.hotspot.get()
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        Ok(call(&self.client, &net::HotspotPassword {}, CALL_TIMEOUT)?.password)
    }

    fn app_streams(&mut self) -> PortResult<Vec<AppVolume>> {
        Ok(call(&self.client, &audio::AppStreams {}, CALL_TIMEOUT)?.streams)
    }

    fn sound_routes(&mut self) -> PortResult<audio::RoutesReply> {
        call(&self.client, &audio::Routes {}, CALL_TIMEOUT)
    }

    fn level(&mut self, watch: bool) -> Option<u8> {
        let renew = self
            .seen_level
            .1
            .is_none_or(|at| at.elapsed() >= LEVEL_RENEW);
        if !watch || renew {
            let on = audio::WatchLevel { on: watch };
            let _ = call(&self.client, &on, CALL_TIMEOUT);
            self.seen_level.1 = watch.then(Instant::now);
        }
        if let Some(sub) = &self.level {
            while let Ok(Some(l)) = sub.try_recv() {
                self.seen_level.0 = Some(l.percent);
            }
        }
        self.seen_level.0.filter(|_| watch)
    }

    fn change_net(&mut self, c: NetCall) -> PortResult<()> {
        let c = match more_net(&self.client, c) {
            Ok(reply) => return net_done(reply?),
            Err(c) => c,
        };
        let reply = match c {
            NetCall::SetWifi(on) => call(&self.client, &net::SetWifi { on }, CALL_TIMEOUT)?,
            NetCall::Disconnect => call(&self.client, &net::Disconnect {}, CALL_TIMEOUT)?,
            NetCall::Forget(ssid) => call(&self.client, &net::Forget { ssid }, CALL_TIMEOUT)?,
            NetCall::Renew(interface) => {
                let set = net::SetIpv4 {
                    interface,
                    config: Ipv4Config::Renew,
                };
                call(&self.client, &set, SLOW_TIMEOUT)?
            }
            // the others went to `more_net` above
            _ => return Err(PortError::Failed),
        };
        net_done(reply)
    }

    fn sound_outputs(&mut self) -> PortResult<audio::OutputsReply> {
        call(&self.client, &audio::Outputs {}, CALL_TIMEOUT)
    }

    fn microphones(&mut self) -> PortResult<audio::InputsReply> {
        call(&self.client, &audio::Inputs {}, CALL_TIMEOUT)
    }

    fn change_audio(&mut self, c: AudioCall) -> PortResult<()> {
        let reply = match c {
            AudioCall::Volume(percent) => {
                call(&self.client, &audio::SetVolume { percent }, CALL_TIMEOUT)?
            }
            AudioCall::Mute(on) => call(&self.client, &audio::SetMute { on }, CALL_TIMEOUT)?,
            AudioCall::Output(id) => call(&self.client, &audio::SetOutput { id }, CALL_TIMEOUT)?,
            AudioCall::Input(id) => call(&self.client, &audio::SetInput { id }, CALL_TIMEOUT)?,
            AudioCall::AppVolume(app, percent) => {
                let set = audio::SetAppVolume { app, percent };
                call(&self.client, &set, CALL_TIMEOUT)?
            }
            AudioCall::CallDevice(output, input) => {
                let set = audio::SetCallDevice { output, input };
                call(&self.client, &set, CALL_TIMEOUT)?
            }
            AudioCall::AppOutput(app, output) => {
                let set = audio::SetAppOutput { app, output };
                call(&self.client, &set, CALL_TIMEOUT)?
            }
        };
        audio_done(reply)
    }
}

fn saved_name(ssid: String) -> SavedNetwork {
    SavedNetwork {
        ssid,
        auto_connect: true,
        hidden: false,
    }
}

/// The changes added for Settings (`Err`: another change, given back).
fn more_net(client: &Client, c: NetCall) -> Result<PortResult<NetReply>, NetCall> {
    let t = CALL_TIMEOUT;
    Ok(match c {
        NetCall::AutoConnect(ssid, on) => call(client, &net::SetAutoConnect { ssid, on }, t),
        NetCall::Airplane(on) => call(client, &net::SetAirplane { on }, t),
        NetCall::TryIpv4(interface, config) => {
            call(client, &net::TryIpv4 { interface, config }, SLOW_TIMEOUT)
        }
        NetCall::KeepIpv4(interface) => call(client, &net::KeepIpv4 { interface }, t),
        NetCall::RevertIpv4(interface) => call(client, &net::RevertIpv4 { interface }, t),
        NetCall::Ipv6(interface, config) => call(client, &net::SetIpv6 { interface, config }, t),
        NetCall::Hotspot(set) => call(client, &*set, t),
        other => return Err(other),
    })
}

impl ConnectPort for super::bus::BusStatus {
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>> {
        self.connect.networks()
    }

    fn known(&mut self) -> PortResult<Vec<String>> {
        self.connect.known()
    }

    fn saved(&mut self) -> PortResult<Vec<SavedNetwork>> {
        self.connect.saved()
    }

    fn begin_join(&mut self, join: JoinCall) -> PortResult<()> {
        self.connect.begin_join(join)
    }

    fn join_answer(&mut self) -> Option<PortResult<JoinOutcome>> {
        self.connect.join_answer()
    }

    fn ipv4_trial(&mut self) -> PortResult<Ipv4Trial> {
        self.connect.ipv4_trial()
    }

    fn ipv6(&mut self) -> PortResult<Ipv6State> {
        self.connect.ipv6()
    }

    fn hotspot(&mut self) -> PortResult<Hotspot> {
        self.connect.hotspot()
    }

    fn hotspot_password(&mut self) -> PortResult<Option<Secret>> {
        self.connect.hotspot_password()
    }

    fn app_streams(&mut self) -> PortResult<Vec<AppVolume>> {
        self.connect.app_streams()
    }

    fn sound_routes(&mut self) -> PortResult<audio::RoutesReply> {
        self.connect.sound_routes()
    }

    fn level(&mut self, watch: bool) -> Option<u8> {
        self.connect.level(watch)
    }

    fn change_net(&mut self, call: NetCall) -> PortResult<()> {
        self.connect.change_net(call)
    }

    fn sound_outputs(&mut self) -> PortResult<audio::OutputsReply> {
        self.connect.sound_outputs()
    }

    fn microphones(&mut self) -> PortResult<audio::InputsReply> {
        self.connect.microphones()
    }

    fn change_audio(&mut self, call: AudioCall) -> PortResult<()> {
        self.connect.change_audio(call)
    }
}
