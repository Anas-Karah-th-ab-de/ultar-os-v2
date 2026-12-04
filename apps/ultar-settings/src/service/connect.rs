//! The changes asked of the network and sound services from their pages (Settings › Wi-Fi,
//! Network, Sound): part of the status port ([`super::StatusPort`] requires it), over the
//! bus ([`BusConnect`], held by the bus status port) and for tests ([`FakeConnect`]).
//! A Wi-Fi password goes from the dialog's field into the one `net.join` call as a
//! [`Secret`]; the fake records that it was given, never its text in the call log.

use super::bus::{call, CALL_TIMEOUT, SLOW_TIMEOUT};
use super::fake::Shared;
use super::{PortError, PortResult};
use std::sync::mpsc::{Receiver, TryRecvError};
use ultar_bus::messages::audio::{self, AudioOutcome, AudioReply, Output};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{self, Ipv4Config, JoinOutcome, NetOutcome, NetReply, NetworkInfo};
use ultar_bus::{Client, Text};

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
}

/// What the Wi-Fi, Network and Sound pages ask of their services.
pub trait ConnectPort {
    /// `net.networks`: every access point around. A search takes seconds (about 7 on a
    /// real card): the first call starts it and answers `None`, later calls answer `None`
    /// until the list is there – the page shows that it searches and stays usable.
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>>;
    /// `net.known`: the saved networks.
    fn known(&mut self) -> PortResult<Vec<String>>;
    /// `net.join`: joins a network (the password, if any, only in this call).
    fn join(
        &mut self,
        ssid: &str,
        secret: Option<Secret>,
        remember: bool,
    ) -> PortResult<JoinOutcome>;
    /// A change of the network service.
    fn change_net(&mut self, call: NetCall) -> PortResult<()>;
    /// `audio.outputs` (`inputs`: `audio.inputs`).
    fn devices(&mut self, inputs: bool) -> PortResult<Vec<Output>>;
    /// A change of the sound service.
    fn change_audio(&mut self, call: AudioCall) -> PortResult<()>;
}

/// The network and sound services over the bus.
pub struct BusConnect {
    client: Client,
    /// The answer of the running search (its own thread: the window keeps drawing).
    search: Option<Receiver<PortResult<Vec<NetworkInfo>>>>,
}

impl BusConnect {
    /// Calls the services over `client`.
    pub fn new(client: Client) -> BusConnect {
        BusConnect {
            client,
            search: None,
        }
    }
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

fn net_done(reply: NetReply) -> PortResult<()> {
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
        if let Some(rx) = &self.search {
            return match rx.try_recv() {
                Ok(answer) => {
                    self.search = None;
                    answer.map(Some)
                }
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => {
                    self.search = None;
                    Err(PortError::Failed)
                }
            };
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

    fn join(
        &mut self,
        ssid: &str,
        secret: Option<Secret>,
        remember: bool,
    ) -> PortResult<JoinOutcome> {
        let join = net::Join {
            ssid: ssid.to_owned(),
            secret,
            remember,
        };
        Ok(call(&self.client, &join, SLOW_TIMEOUT)?.outcome)
    }

    fn change_net(&mut self, c: NetCall) -> PortResult<()> {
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
        };
        net_done(reply)
    }

    fn devices(&mut self, inputs: bool) -> PortResult<Vec<Output>> {
        if inputs {
            Ok(call(&self.client, &audio::Inputs {}, CALL_TIMEOUT)?.inputs)
        } else {
            Ok(call(&self.client, &audio::Outputs {}, CALL_TIMEOUT)?.outputs)
        }
    }

    fn change_audio(&mut self, c: AudioCall) -> PortResult<()> {
        let reply = match c {
            AudioCall::Volume(percent) => {
                call(&self.client, &audio::SetVolume { percent }, CALL_TIMEOUT)?
            }
            AudioCall::Mute(on) => call(&self.client, &audio::SetMute { on }, CALL_TIMEOUT)?,
            AudioCall::Output(id) => call(&self.client, &audio::SetOutput { id }, CALL_TIMEOUT)?,
            AudioCall::Input(id) => call(&self.client, &audio::SetInput { id }, CALL_TIMEOUT)?,
        };
        audio_done(reply)
    }
}

/// The network and sound services of the tests: their data in the shared world.
#[derive(Debug, Clone)]
pub struct FakeConnect(pub Shared);

/// What the fake network and sound services hold.
#[derive(Debug, Clone, Default)]
pub struct ConnectWorld {
    /// Access points (`None`: the call fails).
    pub networks: Option<Vec<NetworkInfo>>,
    /// The search is still running (the list is not there yet).
    pub searching: bool,
    /// Saved networks (`None`: the call fails).
    pub known: Option<Vec<String>>,
    /// The answer of the next joins (`None`: connected).
    pub join_answer: Option<JoinOutcome>,
    /// Every join: network, password, save.
    pub joins: Vec<(String, Option<Secret>, bool)>,
    /// Outputs (`None`: the call fails).
    pub outputs: Option<Vec<Output>>,
    /// Microphones (`None`: the call fails).
    pub inputs: Option<Vec<Output>>,
}

#[path = "connect_fake.rs"]
mod fake_impl;

impl ConnectPort for super::bus::BusStatus {
    fn networks(&mut self) -> PortResult<Option<Vec<NetworkInfo>>> {
        self.connect.networks()
    }

    fn known(&mut self) -> PortResult<Vec<String>> {
        self.connect.known()
    }

    fn join(
        &mut self,
        ssid: &str,
        secret: Option<Secret>,
        remember: bool,
    ) -> PortResult<JoinOutcome> {
        self.connect.join(ssid, secret, remember)
    }

    fn change_net(&mut self, call: NetCall) -> PortResult<()> {
        self.connect.change_net(call)
    }

    fn devices(&mut self, inputs: bool) -> PortResult<Vec<Output>> {
        self.connect.devices(inputs)
    }

    fn change_audio(&mut self, call: AudioCall) -> PortResult<()> {
        self.connect.change_audio(call)
    }
}
