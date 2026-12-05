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

#[test]
fn only_settings_and_the_phone_get_the_device_identity() {
    let rig = Rig::new("identity");
    beelink().write_ultar_root(&rig.root);
    rig.standard_depot();
    let code = DeviceCode::of(&Secret::from_bytes([5; 32])).to_string();
    let serial = SerialNumber::new("KM1", "A0", 77).unwrap().to_string();
    let run = Path::new(ultar_ident::RUN_DIR);
    write(
        &rig.root,
        &run.join(ultar_ident::CODE_FILE).to_string_lossy(),
        &format!("{code}\n"),
    );
    write(
        &rig.root,
        &run.join(ultar_ident::ANCHOR_STATE_FILE).to_string_lossy(),
        "same\n",
    );
    write(&rig.root, ultar_ident::SERIAL_FILE, &format!("{serial}\n"));

    let dir = rig.root.parent().unwrap();
    let socket = |name: &str| -> PathBuf { dir.join(format!("{name}.sock")) };
    let peer = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let _broker = Broker::builder(shipped_policy())
        .listen(&socket("devd"), peer("system.devd"))
        .listen(&socket("settings"), peer("app.settings"))
        .listen(&socket("phone"), peer("app.phone"))
        .listen(&socket("stranger"), peer("app.some-store-app"))
        .listen(&socket("admin"), peer("system.admin"))
        .start()
        .unwrap();
    let connect = |name: &str| Client::connect(&socket(name), ClientOptions::named(name)).unwrap();
    let devd = connect("devd");
    let endpoint = Daemon::register(&devd).unwrap();
    let mut daemon = Daemon::start(rig.config(), Box::new(devd.clone())).unwrap();
    let server = std::thread::spawn(move || daemon.serve(&endpoint));

    let expected = DeviceIdentityReply {
        code: Some(code),
        serial: Some(serial),
        hardware_changed: false,
    };
    for app in ["settings", "phone"] {
        assert_eq!(
            connect(app).call(&DeviceIdentity {}, WAIT).unwrap(),
            expected,
            "{app}"
        );
    }
    assert!(matches!(
        connect("stranger").call(&DeviceIdentity {}, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));

    // other hardware is reported; a damaged code is not passed on
    write(
        &rig.root,
        &run.join(ultar_ident::ANCHOR_STATE_FILE).to_string_lossy(),
        "foreign mac,disk\n",
    );
    write(
        &rig.root,
        &run.join(ultar_ident::CODE_FILE).to_string_lossy(),
        "UGK-0000\n",
    );
    let reply = connect("settings").call(&DeviceIdentity {}, WAIT).unwrap();
    assert!(reply.hardware_changed);
    assert_eq!(reply.code, None);

    connect("admin").call(&Shutdown {}, WAIT).unwrap();
    assert!(server.join().unwrap().is_ok());
}
