//! On a slow start the settings service comes up long after the launcher (30 s on a busy machine,
//! 2026-12-25). What the person set must count all the same – the default apps, the language and
//! the look of the apps, the autostart –, also when somebody signed in meanwhile.

mod common;

use common::World;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Get, GetReply, PersonValues, SettingValue};
use ultar_bus::{
    Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::follow;
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
call = ["settings.get"]
subscribe = ["settings.changed", "settings.person", "session.state", "account.users"]

[[rule]]
identity = "system.stand_in"
register = ["settings"]
publish = ["settings.changed", "settings.person", "session.state", "account.users"]
"#;
const WEB: &str = "[open]\nschemes = [\"http\", \"https\"]\n";

fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + common::WAIT;
    while !f() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The settings service, up from now on; at first more questions come than its queue holds.
fn settings(client: &Client) {
    let endpoint = client.register("settings").unwrap();
    let full = Instant::now() + Duration::from_millis(500);
    std::thread::spawn(move || {
        while let Ok(req) = endpoint.recv() {
            if Instant::now() < full {
                let _ = req.fail(ErrorCode::ServiceBusy);
                continue;
            }
            let _ = req.respond::<Get>(|g| {
                let web = || SettingValue::Text("store.web".to_owned());
                let value = (g.key == "apps.default.web").then(web);
                Ok(GetReply { value })
            });
        }
    });
}

#[test]
fn settings_that_come_up_late_count_all_the_same() {
    let mut world = World::new("late-settings");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("stand-in.sock"), fixed("system.stand_in"))
        .start()
        .unwrap();
    let launcher = world.open_default();
    for (id, system) in [("browser", true), ("store.web", false)] {
        let package = world.package_args(id, &["info"], WEB, system);
        launcher.install(&package).unwrap();
    }
    let life = Lifecycle::new();
    let serving = {
        let (launcher, life) = (Arc::clone(&launcher), life.clone());
        let socket = world.path("launcher.sock");
        std::thread::spawn(move || follow::serve(socket, launcher, life))
    };
    let options = ClientOptions::named("late-test");
    let stand_in = Client::connect(&world.path("stand-in.sock"), options).unwrap();
    // somebody signs in before the settings are there
    let state = SessionState {
        user: Some("amal".into()),
        signed_in: vec!["amal".into()],
    };
    stand_in.publish(&state).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let web = || launcher.resolve("https://example.org");
    assert_eq!(web().as_deref(), Some("browser"), "nobody answered yet");
    settings(&stand_in);
    let person = PersonValues {
        user: Some("amal".into()),
    };
    stand_in.publish(&person).unwrap();
    wait_until("the default app the person chose", || {
        web().as_deref() == Some("store.web")
    });
    life.request_stop(StopCause::Request);
    drop(broker);
    serving.join().unwrap();
    world.close();
}
