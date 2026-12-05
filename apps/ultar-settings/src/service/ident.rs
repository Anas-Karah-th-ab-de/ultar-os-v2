//! The device identity for Settings › About (docs/DEVICE-IDENTITY.md §12): the device code, the
//! KM serial number and whether the hardware anchors say other hardware. The app's cell does not
//! see the files `ultar-ident publish` writes, so the device service reads and checks them
//! (`devices.identity`, allowed by the bus policy for this app and the phone only). A service
//! that is missing, refuses or does not answer within [`CALL_TIMEOUT`] means "not available",
//! never an error.

use super::bus::{call, CALL_TIMEOUT};
use ultar_bus::messages::devices::{DeviceIdentity, DeviceIdentityReply};
use ultar_bus::Client;

/// What About shows of the device identity.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Identity {
    /// The device code (`UGK-…`), `None` when not available.
    pub code: Option<String>,
    /// The manufacturer serial number (KM devices only), `None` when not available.
    pub serial: Option<String>,
    /// The anchor check said other hardware (`foreign …`).
    pub foreign: bool,
}

impl From<DeviceIdentityReply> for Identity {
    fn from(reply: DeviceIdentityReply) -> Self {
        Identity {
            code: reply.code,
            serial: reply.serial,
            foreign: reply.hardware_changed,
        }
    }
}

/// Reads the device identity.
pub trait IdentPort {
    /// The identity as published now.
    fn read(&mut self) -> Identity;
}

/// The device service over the bus.
pub struct BusIdent(pub Client);

impl std::fmt::Debug for BusIdent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusIdent")
    }
}

impl IdentPort for BusIdent {
    fn read(&mut self) -> Identity {
        call(&self.0, &DeviceIdentity {}, CALL_TIMEOUT)
            .map(Identity::from)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use ultar_bus::{Broker, ClientOptions, FixedIdentity, Identity as Peer, Policy};

    struct Bus {
        _broker: Broker,
        socket: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ultar-settings-ident-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let socket = dir.join("bus.sock");
            let peer = Arc::new(FixedIdentity::new(Peer::new("app.settings").unwrap()));
            let broker = Broker::builder(Policy::allow_all())
                .listen(&socket, peer)
                .start()
                .unwrap();
            Self {
                _broker: broker,
                socket,
            }
        }

        fn client(&self, name: &str) -> Client {
            Client::connect(&self.socket, ClientOptions::named(name)).unwrap()
        }
    }

    #[test]
    fn the_answer_of_the_device_service_is_shown() {
        let bus = Bus::start("answer");
        let devd = bus.client("devd");
        let endpoint = devd.register("devices").unwrap();
        let server = std::thread::spawn(move || {
            let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
            request
                .respond::<DeviceIdentity>(|_| {
                    Ok(DeviceIdentityReply {
                        code: Some("UGK-W12W-8MBM-5BK7-W".into()),
                        serial: Some("KM1-A0-000123-7".into()),
                        hardware_changed: true,
                    })
                })
                .unwrap();
        });
        let got = BusIdent(bus.client("settings")).read();
        server.join().unwrap();
        assert_eq!(
            got,
            Identity {
                code: Some("UGK-W12W-8MBM-5BK7-W".into()),
                serial: Some("KM1-A0-000123-7".into()),
                foreign: true,
            }
        );
    }

    #[test]
    fn without_the_device_service_nothing_is_available_at_once() {
        let bus = Bus::start("missing");
        let started = Instant::now();
        assert_eq!(BusIdent(bus.client("settings")).read(), Identity::default());
        assert!(started.elapsed() < CALL_TIMEOUT);
    }
}
