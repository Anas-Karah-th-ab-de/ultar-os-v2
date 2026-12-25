//! What Settings hears on the bus under the **shipped** policy. A topic its manifest does not name
//! is refused, and no page says so: it shows less than the device knows. Until 25.12.2026 that was
//! `mesh.relay` – neither the way over the internet nor why a paired device was refused was ever
//! on the page (OFFEN-PLAN 6.3c; found in the VM, the tests of the page have ports of their own).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::mesh::{RelayState, RelayStatus};
use ultar_bus::{
    Broker, BrokerEvent, BrokerObserver, Client, ClientOptions, Identity, Policy, TokenIdentity,
};
use ultar_settings::service::bus::{BusDisplay, BusSettings, BusStatus, BusUpdate};
use ultar_settings::service::mesh::{BusMesh, MeshPort};
use ultar_settings::service::{cloud, foreign, models, net, picker, system, voice};

/// The operations the bus refused.
#[derive(Default)]
struct Refused(Mutex<Vec<String>>);

impl BrokerObserver for Refused {
    fn event(&self, event: &BrokerEvent<'_>) {
        if let BrokerEvent::Refused { operation, .. } = event {
            self.0.lock().unwrap().push(operation.name().to_owned());
        }
    }
}

/// A bus with the shipped policy; peers are who their token says.
fn bus(refused: Arc<Refused>) -> (Broker, PathBuf) {
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let path = std::env::temp_dir().join(format!("settings-rights-{}.sock", std::process::id()));
    let mut auth = TokenIdentity::new();
    for name in ["app.settings", "system.mesh"] {
        auth = auth.with_token(name, Identity::new(name).unwrap());
    }
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .observer(refused)
        .listen(&path, Arc::new(auth))
        .start()
        .unwrap();
    (broker, path)
}

fn connect(path: &std::path::Path, name: &str) -> Client {
    let options = ClientOptions {
        token: Some(name.to_owned()),
        ..ClientOptions::named(name)
    };
    Client::connect(path, options).unwrap()
}

#[test]
fn settings_may_hear_every_topic_its_pages_show() {
    let refused = Arc::new(Refused::default());
    let (_broker, path) = bus(refused.clone());
    let mesh = connect(&path, "system.mesh");
    let said = RelayStatus {
        relay: RelayState::NoToken,
        ..RelayStatus::default()
    };
    mesh.publish(&said).unwrap();
    let app = connect(&path, "app.settings");
    assert_eq!(BusMesh::new(&app).relay().ok(), Some(said));
    // every port of the program that listens to something
    let _ports = (
        (BusSettings::new(app.clone()), BusDisplay::new(app.clone())),
        (BusUpdate::new(app.clone()), BusStatus::new(&app)),
        (
            net::BusNet::new(app.clone()),
            foreign::BusForeign::new(&app),
        ),
        (cloud::BusCloud::new(&app), voice::BusVoice::new(&app)),
        (models::BusModels::new(&app), picker::BusPicker::new(&app)),
        system::BusSystem::new(app.clone()),
    );
    let refused = refused.0.lock().unwrap();
    assert!(refused.is_empty(), "refused: {refused:?}");
}
