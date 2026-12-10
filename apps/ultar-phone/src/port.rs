//! The phone's two outside connections: the call service ([`CallPort`], over the bus in
//! production: [`BusPort`]) and the platform ([`Host`]: clipboard, window, other apps).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::click::WindowOp;
use crate::ident::DeviceIds;
use std::fmt;
use std::time::Duration;
use ultar_bus::messages::call::{
    Answer, Block, Blocked, CallError, CallState, ClearLog, Decline, Dial, Dtmf, Forget, Hangup,
    Hold, Log, LogEntry, Mute, NextCamera, PhonePrefs, Prefs, RingTest, SendText, SetOutput,
    SetPrefs, SetVideo, Share, Snapshot,
};
use ultar_bus::messages::devices::DeviceIdentity;
use ultar_bus::messages::modem::ModemImei;
use ultar_bus::{BusError, Client, ErrorCode, TypedSubscription};

/// A request to the call service.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Request {
    /// `call.dial`.
    Dial(Dial),
    /// `call.answer`.
    Answer(Answer),
    /// `call.decline`.
    Decline(Decline),
    /// `call.hangup`.
    Hangup(Hangup),
    /// `call.hold`.
    Hold(Hold),
    /// `call.mute`.
    Mute(Mute),
    /// `call.output`.
    Output(SetOutput),
    /// `call.dtmf`.
    Dtmf(Dtmf),
    /// `call.video`.
    Video(SetVideo),
    /// `call.camera`.
    Camera(NextCamera),
    /// `call.share`.
    Share(Share),
    /// `call.text`.
    Text(SendText),
    /// `call.forget`.
    Forget(Forget),
    /// `call.block`.
    Block(Block),
    /// `call.clear`.
    Clear(ClearLog),
    /// `call.set_prefs`.
    SetPrefs(SetPrefs),
    /// `call.ring_test`.
    RingTest(RingTest),
}

/// Why a request did not work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortError {
    /// The call service refused with this error.
    Call(CallError),
    /// The call service could not be reached.
    Unreachable,
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PortError::Call(e) => write!(f, "{e}"),
            PortError::Unreachable => f.write_str("call service not reachable"),
        }
    }
}

impl std::error::Error for PortError {}

/// Connection to the call service.
pub trait CallPort {
    /// Sends one request; `Ok(Some(id))` for a dial (the new call), `Ok(None)` otherwise.
    fn send(&mut self, request: Request) -> Result<Option<u32>, PortError>;
    /// The call history, newest first.
    fn log(&mut self, missed_only: bool) -> Result<Vec<LogEntry>, PortError>;
    /// How calls ring and the blocked numbers (`call.prefs`, `call.blocked`); a port without
    /// them has nothing to show.
    fn ring_settings(&mut self) -> Result<(PhonePrefs, Vec<String>), PortError> {
        Err(PortError::Unreachable)
    }
}

/// What the platform does for the phone.
pub trait Host {
    /// Puts text on the clipboard.
    fn copy_text(&mut self, text: &str) -> bool;
    /// Minimises, maximises or closes the window.
    fn window(&mut self, op: WindowOp);
    /// Opens the settings page of the phone.
    fn open_settings(&mut self);
    /// The device identity for `*#06#`; "not available" ([`DeviceIds::default`]) when it
    /// cannot be asked.
    fn device_ids(&mut self) -> DeviceIds;
}

/// The call service over the bus.
pub struct BusPort {
    bus: Client,
    timeout: Duration,
}

fn bus_err(e: BusError) -> PortError {
    match e {
        BusError::Remote(ErrorCode::Service(code)) => CallError::from_code(code)
            .map(PortError::Call)
            .unwrap_or(PortError::Unreachable),
        _ => PortError::Unreachable,
    }
}

impl BusPort {
    /// A port over `bus`; every request waits at most `timeout`.
    pub fn new(bus: Client, timeout: Duration) -> BusPort {
        BusPort { bus, timeout }
    }

    /// Subscription to `call.state` (the retained state arrives first).
    pub fn states(&self) -> Result<TypedSubscription<CallState>, PortError> {
        self.bus.subscribe::<CallState>().map_err(bus_err)
    }

    /// The current state, asked directly.
    pub fn snapshot(&self) -> Result<CallState, PortError> {
        self.bus.call(&Snapshot, self.timeout).map_err(bus_err)
    }

    /// The device identity from the device service (`devices.identity`) and the IMEI from the
    /// modem service (`modem.imei`); "not available" when a service is missing, refuses or does
    /// not answer in time.
    pub fn device_ids(&self) -> DeviceIds {
        let mut ids = self
            .bus
            .call(&DeviceIdentity {}, self.timeout)
            .map(DeviceIds::from)
            .unwrap_or_default();
        let wait = self.timeout.min(crate::ident::IMEI_TIMEOUT);
        ids.imei = self.bus.call(&ModemImei, wait).ok().and_then(|r| r.imei);
        ids
    }
}

impl CallPort for BusPort {
    fn send(&mut self, request: Request) -> Result<Option<u32>, PortError> {
        let t = self.timeout;
        let b = &self.bus;
        let done =
            |r: Result<ultar_bus::messages::call::Done, BusError>| r.map(|_| None).map_err(bus_err);
        match request {
            Request::Dial(d) => b.call(&d, t).map(|r| Some(r.id)).map_err(bus_err),
            Request::Answer(r) => done(b.call(&r, t)),
            Request::Decline(r) => done(b.call(&r, t)),
            Request::Hangup(r) => done(b.call(&r, t)),
            Request::Hold(r) => done(b.call(&r, t)),
            Request::Mute(r) => done(b.call(&r, t)),
            Request::Output(r) => done(b.call(&r, t)),
            Request::Dtmf(r) => done(b.call(&r, t)),
            Request::Video(r) => done(b.call(&r, t)),
            Request::Camera(r) => done(b.call(&r, t)),
            Request::Share(r) => done(b.call(&r, t)),
            Request::Text(r) => done(b.call(&r, t)),
            Request::Forget(r) => done(b.call(&r, t)),
            Request::Block(r) => done(b.call(&r, t)),
            Request::Clear(r) => done(b.call(&r, t)),
            Request::SetPrefs(r) => done(b.call(&r, t)),
            Request::RingTest(r) => done(b.call(&r, t)),
        }
    }

    fn ring_settings(&mut self) -> Result<(PhonePrefs, Vec<String>), PortError> {
        let prefs = self.bus.call(&Prefs, self.timeout).map_err(bus_err)?;
        let blocked = self.bus.call(&Blocked, self.timeout).map_err(bus_err)?;
        Ok((prefs, blocked.numbers))
    }

    fn log(&mut self, missed_only: bool) -> Result<Vec<LogEntry>, PortError> {
        self.bus
            .call(&Log { missed_only }, self.timeout)
            .map(|r| r.entries)
            .map_err(bus_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;
    use ultar_bus::messages::devices::DeviceIdentityReply;
    use ultar_bus::messages::modem::ModemImeiReply;
    use ultar_bus::{Broker, ClientOptions, FixedIdentity, Identity, Policy};

    /// A broker on a socket of its own; every peer is the phone app.
    fn broker(name: &str) -> (Broker, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("ultar-phone-port-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("bus.sock");
        let peer = Arc::new(FixedIdentity::new(Identity::new("app.phone").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&socket, peer)
            .start()
            .unwrap();
        (broker, socket)
    }

    fn client(socket: &std::path::Path, name: &str) -> Client {
        Client::connect(socket, ClientOptions::named(name)).unwrap()
    }

    #[test]
    fn the_device_identity_comes_from_the_device_service() {
        let (_broker, socket) = broker("ids");
        let devd = client(&socket, "devd");
        let endpoint = devd.register("devices").unwrap();
        let server = std::thread::spawn(move || {
            let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
            request
                .respond::<DeviceIdentity>(|_| {
                    Ok(DeviceIdentityReply {
                        code: Some("UGK-W12W-8MBM-5BK7-W".into()),
                        serial: None,
                        hardware_changed: true,
                    })
                })
                .unwrap();
        });
        let ril = client(&socket, "ril");
        let modem = ril.register("modem").unwrap();
        let modem = std::thread::spawn(move || {
            let request = modem.recv_timeout(Duration::from_secs(10)).unwrap();
            let imei = Some("490154203237518".to_string());
            request
                .respond::<ModemImei>(|_| Ok(ModemImeiReply { imei }))
                .unwrap();
        });
        let port = BusPort::new(client(&socket, "phone"), Duration::from_secs(5));
        let ids = port.device_ids();
        server.join().unwrap();
        modem.join().unwrap();
        assert_eq!(
            ids,
            DeviceIds {
                code: Some("UGK-W12W-8MBM-5BK7-W".into()),
                serial: None,
                imei: Some("490154203237518".into()),
            }
        );
    }

    #[test]
    fn without_the_device_service_nothing_is_available_at_once() {
        let (_broker, socket) = broker("none");
        let timeout = Duration::from_millis(1500);
        let port = BusPort::new(client(&socket, "phone"), timeout);
        let started = Instant::now();
        assert_eq!(port.device_ids(), DeviceIds::default());
        assert!(started.elapsed() < timeout);
    }

    #[test]
    fn bus_errors_map_to_port_errors() {
        let e = bus_err(BusError::Remote(ErrorCode::Service(
            CallError::TooManyCalls.code(),
        )));
        assert_eq!(e, PortError::Call(CallError::TooManyCalls));
        assert_eq!(
            bus_err(BusError::Remote(ErrorCode::Service(999))),
            PortError::Unreachable
        );
        assert_eq!(bus_err(BusError::Timeout), PortError::Unreachable);
        assert_eq!(
            PortError::Unreachable.to_string(),
            "call service not reachable"
        );
        assert!(PortError::Call(CallError::UnknownCall)
            .to_string()
            .contains('1'));
    }
}
