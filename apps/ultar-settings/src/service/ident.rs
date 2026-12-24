//! The device identity for Settings › About (docs/archiv/DEVICE-IDENTITY.md §12): the device code, the
//! KM serial number and whether the hardware anchors say other hardware. The app's cell does not
//! see the files `ultar-ident publish` writes, so the device service reads and checks them
//! (`devices.identity`, allowed by the bus policy for this app and the phone only). A service
//! that is missing, refuses or does not answer within [`CALL_TIMEOUT`] means "not available",
//! never an error. The IMEI comes from the modem service (`modem.imei`, same two apps) with the
//! shorter [`IMEI_TIMEOUT`]; without a modem the bus says "no such service" at once, so About
//! is not slower on devices without one. Read through [`super::DevicesPort::identity`].

use std::time::Duration;

use ultar_bus::messages::devices::DeviceIdentityReply;

/// What About shows of the device identity.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Identity {
    /// The device code (`UGK-…`), `None` when not available.
    pub code: Option<String>,
    /// The manufacturer serial number (KM devices only), `None` when not available.
    pub serial: Option<String>,
    /// The anchor check said other hardware (`foreign …`).
    pub foreign: bool,
    /// The IMEI of the modem (checked by the modem service), `None` without a modem.
    pub imei: Option<String>,
}

/// Longest wait for the modem service's IMEI.
pub const IMEI_TIMEOUT: Duration = Duration::from_secs(1);

impl From<DeviceIdentityReply> for Identity {
    fn from(reply: DeviceIdentityReply) -> Self {
        Identity {
            code: reply.code,
            serial: reply.serial,
            foreign: reply.hardware_changed,
            imei: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::bus::{BusDevices, CALL_TIMEOUT};
    use crate::service::DevicesPort;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Instant;
    use ultar_bus::messages::devices::DeviceIdentity;
    use ultar_bus::messages::modem::{ModemImei, ModemImeiReply};
    use ultar_bus::Client;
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
        let ril_client = bus.client("ril");
        let modem = ril_client.register("modem").unwrap();
        let ril = std::thread::spawn(move || {
            let _client = ril_client;
            let request = modem.recv_timeout(Duration::from_secs(10)).unwrap();
            request
                .respond::<ModemImei>(|_| {
                    Ok(ModemImeiReply {
                        imei: Some("490154203237518".into()),
                    })
                })
                .unwrap();
        });
        let got = BusDevices(bus.client("settings")).identity();
        server.join().unwrap();
        ril.join().unwrap();
        assert_eq!(
            got,
            Identity {
                code: Some("UGK-W12W-8MBM-5BK7-W".into()),
                serial: Some("KM1-A0-000123-7".into()),
                foreign: true,
                imei: Some("490154203237518".into()),
            }
        );
    }

    #[test]
    fn without_the_device_service_nothing_is_available_at_once() {
        let bus = Bus::start("missing");
        let started = Instant::now();
        assert_eq!(
            BusDevices(bus.client("settings")).identity(),
            Identity::default()
        );
        assert!(started.elapsed() < CALL_TIMEOUT);
        assert!(started.elapsed() < IMEI_TIMEOUT, "no modem: no wait");
    }
}
