//! Super+P goes to the display service (`display.apply`) – over a real broker, with a
//! stand-in for the service. The shell neither reports displays to the settings nor gives
//! the compositor an arrangement of its own (OFFEN-PLAN 4.15).
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::display_service::{Apply, ApplyReply, Change, Projection, SERVICE};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_desktop::ports::bus::BusPorts;
use ultar_desktop::ports::DisplayPort;

#[test]
fn a_projection_reaches_the_display_service_and_nobody_else_is_an_error() {
    let dir = std::env::temp_dir().join(format!("ultar-displays-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bus = dir.join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity)
        .start()
        .unwrap();
    let shell = Client::connect(&bus, ClientOptions::named("shell")).unwrap();
    let ports = BusPorts::new(shell);
    assert!(ports.project(Projection::Mirror).is_err(), "no service yet");

    let service = Client::connect(&bus, ClientOptions::named("displayd")).unwrap();
    let endpoint = service.register(SERVICE).unwrap();
    let asked = std::thread::spawn(move || {
        let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
        let change = request.decode::<Apply>().unwrap().change;
        request.reply(&ApplyReply::default()).unwrap();
        change
    });
    ports.project(Projection::SecondOnly).unwrap();
    assert_eq!(
        asked.join().unwrap(),
        Change::Projection(Projection::SecondOnly)
    );
    // the broker wakes its gate through its socket: it ends before the folder goes
    drop(broker);
    std::fs::remove_dir_all(&dir).unwrap();
}
