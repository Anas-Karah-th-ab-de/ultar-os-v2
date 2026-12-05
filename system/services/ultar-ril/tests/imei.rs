//! `modem.imei` behind a broker with the shipped bus policy: Settings and the phone get the
//! IMEI (also with the radio off), any other app is refused by the broker, and the two apps
//! still may not drive the modem.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::call::Cellular;
use ultar_bus::messages::modem::{ModemDial, ModemImei, ModemImeiReply, ModemState};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_ril::bus::ModemService;
use ultar_ril::engine::Engine;
use ultar_ril::rfs::Rfs;
use ultar_ril::MockLink;

const WAIT: Duration = Duration::from_secs(10);
const PEERS: [&str; 4] = [
    "system.ril",
    "app.settings",
    "app.phone",
    "app.some-store-app",
];

fn connect(dir: &Path, name: &str) -> Client {
    let socket = dir.join(format!("{name}.sock"));
    Client::connect(&socket, ClientOptions::named(name)).unwrap()
}

#[test]
fn only_settings_and_the_phone_get_the_imei() {
    let dir = std::env::temp_dir().join(format!("ultar-ril-imei-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/bus-policy.toml");
    let mut builder = Broker::builder(Policy::load(&file).unwrap());
    for name in PEERS {
        let peer = Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        builder = builder.listen(&dir.join(format!("{name}.sock")), peer);
    }
    let broker = builder.start().unwrap();

    let mut service = ModemService::new(connect(&dir, "system.ril")).unwrap();
    let mut engine = Engine::new(MockLink::new(), Rfs::new(dir.join("rfs")));
    engine.st.imei = "490154203237518".into();
    let stop = Arc::new(AtomicBool::new(false));
    let running = stop.clone();
    let server = std::thread::spawn(move || {
        while !running.load(Ordering::Relaxed) {
            // radio off: the IMEI is still answered
            let state = ModemState {
                cellular: Cellular::Airplane,
                ..ModemState::default()
            };
            service.serve(&mut engine, state).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    let expected = ModemImeiReply {
        imei: Some("490154203237518".into()),
    };
    for app in ["app.settings", "app.phone"] {
        let client = connect(&dir, app);
        assert_eq!(client.call(&ModemImei, WAIT).unwrap(), expected, "{app}");
        let dial = ModemDial {
            number: "0933".into(),
        };
        assert!(
            matches!(
                client.call(&dial, WAIT),
                Err(BusError::Remote(ErrorCode::PermissionDenied))
            ),
            "{app} may not dial"
        );
    }
    assert!(matches!(
        connect(&dir, "app.some-store-app").call(&ModemImei, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));

    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
    drop(broker); // before its sockets go: stopping wakes the gates through them
    let _ = std::fs::remove_dir_all(dir);
}
