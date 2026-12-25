//! The texts of the services' refusals: the tables against the contracts, every text in every
//! language, and real calls over a bus to stand-in services that refuse.

use super::*;
use crate::service::bus::{BusDisplay, BusSettings, BusStatus};
use crate::service::connect::{ConnectPort, NetCall};
use crate::service::system::{BusSystem, SystemPort};
use crate::service::{BtCall, DisplayPort, SettingsPort, StatusPort};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;
use ultar_bus::messages::bluetooth::{BtReply, Set};
use ultar_bus::messages::docsign::{ForgetProvider, ForgetProviderReply, PROVIDER_SETTING};
use ultar_bus::messages::settings::{SetReply, SettingValue};
use ultar_bus::{
    Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, IncomingRequest, Policy,
};

const WAIT: Duration = Duration::from_secs(10);

/// The values of the constants `pub const <prefix>…: u32 = <n>;` in `source` (from `start` on,
/// up to the first line that closes a block).
fn codes(source: &str, start: &str, prefix: &str) -> Vec<u32> {
    let from = source.find(start).expect("start of the codes");
    source[from..]
        .lines()
        .take_while(|l| *l != "}")
        .filter_map(|l| l.trim().strip_prefix(prefix))
        .filter_map(|l| l.split('=').nth(1))
        .map(|n| n.trim().trim_end_matches(';').parse().expect("a number"))
        .collect()
}

#[test]
fn every_code_of_the_display_service_and_the_launcher_has_its_text() {
    let display = include_str!("../../../../system/core/ultar-bus/src/messages/display_service.rs");
    let display = codes(display, "pub mod code {", "pub const ");
    assert_eq!(display.len(), 10, "{display:?}");
    for code in display {
        assert!(display_key(code).is_some(), "display code {code}");
    }
    let launcher = include_str!("../../../../system/core/ultar-bus/src/messages/launcher.rs");
    let launcher = codes(launcher, "pub const ERROR_UNKNOWN_APP", "pub const ERROR_");
    assert!(launcher.len() >= 15, "{launcher:?}");
    for code in launcher {
        assert!(launcher_key(code).is_some(), "launcher code {code}");
    }
}

#[test]
fn the_same_number_says_what_it_means_at_the_service_that_refused() {
    let key = |service: &str, code| service_text(service, code).key;
    assert_eq!(key("settings", 5), "app.settings.error.code.5");
    assert_eq!(
        key("display", 5),
        "app.settings.error.display.no_compositor"
    );
    assert_eq!(key("launcher", 5), "app.settings.error.launcher.platform");
    assert_eq!(key("update", 5), update_contract::error_key(5));
    // a service without codes of its own, a code without a text: "the service refused"
    for (service, code) in [
        ("net", 5),
        ("bluetooth", 1),
        ("settings", 99),
        ("display", 0),
    ] {
        assert_eq!(key(service, code), REFUSED, "{service} {code}");
    }
}

#[test]
fn every_text_of_a_refusal_is_there_in_every_language() {
    let mut keys = vec![REFUSED.to_owned()];
    keys.extend((1..=SETTINGS_LAST).map(|c| format!("app.settings.error.code.{c}")));
    keys.extend((0..32).filter_map(display_key).map(str::to_owned));
    keys.extend((0..32).filter_map(launcher_key).map(str::to_owned));
    for outcome in [
        BtOutcome::SwitchOff,
        BtOutcome::Unsupported,
        BtOutcome::UnknownDevice,
        BtOutcome::Busy,
    ] {
        if let Err(PortError::Refused(t)) = bt_done(outcome) {
            keys.push(t.key);
        } else {
            panic!("{outcome:?} has a reason");
        }
    }
    for lang in [
        ultar_i18n::Lang::Ar,
        ultar_i18n::Lang::En,
        ultar_i18n::Lang::De,
    ] {
        let tr = crate::i18n::translator(lang, None);
        for key in &keys {
            assert!(tr.has(key), "{lang:?}: {key}");
        }
    }
}

/// A broker in a folder of its own; the stand-in services and the app connect to it.
struct World {
    dir: PathBuf,
    socket: PathBuf,
    broker: Option<Broker>,
    clients: Vec<Client>,
}

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!(
            "ultar-settings-errors-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let socket = dir.join("bus.sock");
        let peer = Arc::new(FixedIdentity::new(
            Identity::new("app.settings").expect("id"),
        ));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&socket, peer)
            .start()
            .expect("broker");
        World {
            dir,
            socket,
            broker: Some(broker),
            clients: Vec::new(),
        }
    }

    fn client(&self, name: &str) -> Client {
        Client::connect(&self.socket, ClientOptions::named(name)).expect("client")
    }

    /// A stand-in for `service` that answers `count` requests with `answer`.
    fn serve(
        &mut self,
        service: &str,
        count: usize,
        answer: impl Fn(IncomingRequest) + Send + 'static,
    ) -> JoinHandle<()> {
        let client = self.client(service);
        let endpoint = client.register(service).expect("register");
        self.clients.push(client);
        std::thread::spawn(move || {
            for _ in 0..count {
                answer(endpoint.recv_timeout(WAIT).expect("a request"));
            }
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // the broker wakes its gate through the socket: stop it before the folder goes
        self.clients.clear();
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn refused<T>(key: &str) -> PortResult<T> {
    Err(PortError::Refused(Text::key(key)))
}

fn fail(code: u32) -> impl Fn(IncomingRequest) + Send + 'static {
    move |r| r.fail(ErrorCode::Service(code)).expect("answer")
}

/// The display service without its compositor (code 5) is not "the device does not support
/// this" (code 5 of the settings service); the launcher's "busy" is the launcher's.
#[test]
fn each_service_that_refuses_is_said_with_its_own_reason() {
    let mut w = World::new("codes");
    let servers = [
        w.serve(disp::SERVICE, 1, fail(disp::code::NO_COMPOSITOR)),
        w.serve(launcher::SERVICE, 1, fail(launcher::ERROR_BUSY)),
        w.serve("settings", 1, fail(5)),
        w.serve("net", 1, fail(5)),
    ];
    let app = w.client("settings-app");
    assert_eq!(
        BusDisplay::new(app.clone()).identify(Vec::new()),
        refused("app.settings.error.display.no_compositor")
    );
    assert_eq!(
        BusSystem::new(app.clone()).app_revoke("org.example.app", "camera"),
        refused("app.settings.error.launcher.busy")
    );
    assert_eq!(
        BusSettings::new(app.clone()).set("display.scale", SettingValue::Integer(2)),
        refused("app.settings.error.code.5")
    );
    let mut status = BusStatus::new(&app);
    assert_eq!(status.change_net(NetCall::SetWifi(true)), refused(REFUSED));
    for server in servers {
        server.join().expect("stand-in");
    }
}

/// The switch of the Bluetooth page reaches `bluetooth.set`; a hardware switch that keeps the
/// radio off is said as such (before: "the request did not complete").
#[test]
fn the_bluetooth_radio_is_switched_and_a_blocked_radio_says_why() {
    let mut w = World::new("bt");
    let (asked, said) = mpsc::channel();
    let server = w.serve("bluetooth", 2, move |r| {
        let set = r.decode::<Set>().expect("bluetooth.set");
        asked.send(set.on).expect("test");
        let outcome = if set.on {
            BtOutcome::SwitchOff
        } else {
            BtOutcome::Done
        };
        r.reply(&BtReply { outcome }).expect("answer");
    });
    let app = w.client("settings-app");
    let mut status = BusStatus::new(&app);
    assert_eq!(status.bt_call(BtCall::Power(false)), Ok(()));
    assert_eq!(
        status.bt_call(BtCall::Power(true)),
        refused("app.settings.bt.error.switch_off")
    );
    server.join().expect("stand-in");
    assert_eq!(said.try_iter().collect::<Vec<_>>(), vec![false, true]);
}

/// The provider of time stamps entered in the settings, also once more with the same address:
/// the signing service forgets the authority it knew. Another setting, or an address the settings
/// refuse, is none of its business.
#[test]
fn a_provider_entered_anew_is_told_to_the_signing_service() {
    let mut w = World::new("provider");
    let (told, forgets) = mpsc::channel();
    let signing = w.serve("docsign", 2, move |r| {
        r.decode::<ForgetProvider>().expect("forget_provider");
        told.send(()).expect("test");
        r.reply(&ForgetProviderReply::default()).expect("answer");
    });
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let settings = w.serve("settings", 4, move |r| {
        match calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            3 => r.fail(ErrorCode::Service(5)),
            n => r.reply(&SetReply { changed: n != 2 }),
        }
        .expect("answer");
    });
    let mut port = BusSettings::new(w.client("settings-app"));
    let address = || SettingValue::Text("https://stamp.example/tsr".into());
    assert_eq!(port.set("privacy.file_history", address()), Ok(()));
    assert_eq!(forgets.try_iter().count(), 0);
    for _ in 0..2 {
        assert_eq!(port.set(PROVIDER_SETTING, address()), Ok(()));
    }
    let refused = port.set(PROVIDER_SETTING, address());
    assert_eq!(refused, self::refused("app.settings.error.code.5"));
    settings.join().expect("stand-in");
    signing.join().expect("stand-in");
    assert_eq!(forgets.try_iter().count(), 2);
}
