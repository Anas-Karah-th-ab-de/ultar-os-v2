//! An address for an app that runs (OFFEN-PLAN 2.7, 6.13 b), over a real bus under the shipped
//! policy, as the browser's identity: the launcher (a double here) says that one waits, the app
//! fetches it, and a window that sleeps on the descriptor wakes up for it.

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{OpeningWaits, TakeOpening, TakeOpeningReply};
use ultar_bus::{Broker, Client, ClientOptions, Identity, Policy, TokenIdentity};
use ultar_pick::Openings;

fn connect(path: &Path, name: &str) -> Client {
    let options = ClientOptions {
        token: Some(name.to_owned()),
        ..ClientOptions::named(name)
    };
    Client::connect(path, options).unwrap()
}

fn bus(tag: &str) -> (Broker, PathBuf) {
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let path = std::env::temp_dir().join(format!("pick-open-{}-{tag}.sock", std::process::id()));
    let mut auth = TokenIdentity::new();
    for name in ["app.browser", "app.editor", "system.launcher"] {
        auth = auth.with_token(name, Identity::new(name).unwrap());
    }
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&path, Arc::new(auth))
        .start()
        .unwrap();
    (broker, path)
}

/// What waits, given once to `app.browser` alone.
type Waiting = Arc<Mutex<Option<TakeOpeningReply>>>;

fn launcher(path: &Path) -> (Client, Waiting) {
    let (client, waiting) = (connect(path, "system.launcher"), Waiting::default());
    let (endpoint, kept) = (client.register("launcher").unwrap(), waiting.clone());
    std::thread::spawn(move || {
        endpoint.run(|request| {
            let mine = request.caller() == "app.browser";
            let _ = request.respond::<TakeOpening>(|_| {
                let kept = kept.lock().unwrap().take_if(|_| mine);
                Ok(kept.unwrap_or_default())
            });
        });
    });
    (client, waiting)
}

fn address(uri: &str) -> TakeOpeningReply {
    TakeOpeningReply {
        uri: Some(uri.to_owned()),
        activation_token: Some(7),
    }
}

/// Whether something arrives within `ms`.
fn rings(openings: &Openings, ms: i64) -> bool {
    let mut fds = [PollFd::from_borrowed_fd(openings.fd(), PollFlags::IN)];
    let wait = Timespec {
        tv_sec: ms / 1000,
        tv_nsec: ms % 1000 * 1_000_000,
    };
    poll(&mut fds, Some(&wait)).unwrap() > 0
}

#[test]
fn an_address_wakes_the_app_it_is_for_and_is_taken_once() {
    let (_broker, path) = bus("wake");
    let (launcher, waiting) = launcher(&path);
    // it came just before the app was there
    *waiting.lock().unwrap() = Some(address("https://example.org/early"));
    let mut openings = Openings::follow(connect(&path, "app.browser"), "browser").unwrap();
    assert!(rings(&openings, 10_000));
    assert_eq!(openings.take(), Some(address("https://example.org/early")));
    assert_eq!(openings.take(), None);
    assert!(!rings(&openings, 50), "quiet again");
    // another app's is not fetched
    *waiting.lock().unwrap() = Some(address("https://example.org/a"));
    let say = |app: &str| {
        let app = app.to_owned();
        launcher.publish(&OpeningWaits { app }).unwrap();
    };
    say("settings");
    assert!(!rings(&openings, 300));
    say("browser");
    assert!(rings(&openings, 10_000));
    assert_eq!(openings.take(), Some(address("https://example.org/a")));
    // said again with nothing there (another process was faster): nothing arrives
    say("browser");
    assert!(!rings(&openings, 300));
    assert_eq!(openings.take(), None);
}

#[test]
fn an_app_without_the_right_follows_nothing() {
    let (_broker, path) = bus("right");
    let (_launcher, _) = launcher(&path);
    assert!(Openings::follow(connect(&path, "app.editor"), "editor").is_none());
}
