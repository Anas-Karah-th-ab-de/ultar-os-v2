//! `devices.identity` behind a broker with the shipped bus policy: Settings and the phone get the
//! checked device identity, any other app is refused by the broker before the daemon sees it.

mod rig;

use rig::kernel_fmt::beelink;
use rig::Rig;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::device_service::Shutdown;
use ultar_bus::messages::devices::{DeviceIdentity, DeviceIdentityReply};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_devd::daemon::Daemon;
use ultar_ident::{DeviceCode, Secret, SerialNumber};

const WAIT: Duration = Duration::from_secs(30);

fn shipped_policy() -> Policy {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/bus-policy.toml");
    Policy::load(&file).unwrap()
}

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path.trim_start_matches('/'));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// Writes the published code and anchor state as `ultar-ident publish` would.
fn publish(root: &Path, code: &str, anchors: &str) {
    let run = Path::new(ultar_ident::RUN_DIR);
    let at = |file: &str| run.join(file).to_string_lossy().into_owned();
    write(root, &at(ultar_ident::CODE_FILE), &format!("{code}\n"));
    write(
        root,
        &at(ultar_ident::ANCHOR_STATE_FILE),
        &format!("{anchors}\n"),
    );
}

/// A broker with the shipped policy, one socket per peer name.
struct Bus {
    dir: PathBuf,
    _broker: Broker,
}

impl Bus {
    const PEERS: [&'static str; 5] = [
        "system.devd",
        "app.settings",
        "app.phone",
        "app.some-store-app",
        "system.admin",
    ];

    fn start(dir: &Path) -> Self {
        let mut builder = Broker::builder(shipped_policy());
        for name in Self::PEERS {
            let peer = Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
            builder = builder.listen(&dir.join(format!("{name}.sock")), peer);
        }
        Self {
            dir: dir.to_path_buf(),
            _broker: builder.start().unwrap(),
        }
    }

    fn connect(&self, name: &str) -> Client {
        let socket = self.dir.join(format!("{name}.sock"));
        Client::connect(&socket, ClientOptions::named(name)).unwrap()
    }

    fn identity(&self, name: &str) -> Result<DeviceIdentityReply, BusError> {
        self.connect(name).call(&DeviceIdentity {}, WAIT)
    }
}

#[test]
fn only_settings_and_the_phone_get_the_device_identity() {
    let rig = Rig::new("identity");
    beelink().write_ultar_root(&rig.root);
    rig.standard_depot();
    let code = DeviceCode::of(&Secret::from_bytes([5; 32])).to_string();
    let serial = SerialNumber::new("KM1", "A0", 77).unwrap().to_string();
    publish(&rig.root, &code, "same");
    let path = format!("{}/{}", ultar_ident::RUN_DIR, ultar_ident::SERIAL_FILE);
    write(&rig.root, &path, &format!("{serial}\n"));

    let bus = Bus::start(rig.root.parent().unwrap());
    let devd = bus.connect("system.devd");
    let endpoint = Daemon::register(&devd).unwrap();
    let mut daemon = Daemon::start(rig.config(), Box::new(devd.clone())).unwrap();
    let server = std::thread::spawn(move || daemon.serve(&endpoint));

    let expected = DeviceIdentityReply {
        code: Some(code),
        serial: Some(serial),
        hardware_changed: false,
    };
    for app in ["app.settings", "app.phone"] {
        assert_eq!(bus.identity(app).unwrap(), expected, "{app}");
    }
    assert!(matches!(
        bus.identity("app.some-store-app"),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));

    // other hardware is reported; a damaged code is not passed on
    publish(&rig.root, "UGK-0000", "foreign mac,disk");
    let reply = bus.identity("app.settings").unwrap();
    assert!(reply.hardware_changed);
    assert_eq!(reply.code, None);

    bus.connect("system.admin")
        .call(&Shutdown {}, WAIT)
        .unwrap();
    assert!(server.join().unwrap().is_ok());
}
