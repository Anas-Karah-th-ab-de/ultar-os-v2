//! A service that is in use for longer than its quiet (by itself, or because a helper is at
//! work), and hears nothing meanwhile: its loop waits instead of asking itself without a
//! pause, and it leaves once the use has ended.
//!
//! One test in a program of its own: the quiet comes from the environment.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::{Broker, Identity, IncomingRequest, Policy, TokenIdentity};
use ultar_service::log::Logger;
use ultar_service::{Lifecycle, Secret};
use ultar_svckit::quiet::IDLE_ENV;
use ultar_svckit::{serve, Bus, CommonArgs, Service};

const POLICY: &str = "[[rule]]\nidentity = \"system.held\"\nregister = [\"held\"]\n";
const QUIET: Duration = Duration::from_secs(5);

/// In use until told otherwise, with a helper that works until told otherwise; counts how
/// often it is asked.
#[derive(Clone, Default)]
struct Held {
    used: Arc<AtomicBool>,
    works: Arc<AtomicBool>,
    asked: Arc<AtomicUsize>,
    left: Arc<AtomicBool>,
}

impl Service for Held {
    fn name(&self) -> &'static str {
        "held"
    }
    fn tick_every(&self) -> Option<Duration> {
        Some(Duration::from_secs(1))
    }
    fn start(&mut self, bus: &Bus<'_, Self>) {
        let works = self.works.clone();
        bus.later(move |_| {
            while works.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
            }
            Box::new(|_, _| {})
        });
    }
    fn request(&mut self, _request: IncomingRequest, _bus: &Bus<'_, Self>) {}
    fn in_use(&self) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.used.load(Ordering::SeqCst)
    }
    fn leaving(&mut self) {
        self.left.store(true, Ordering::SeqCst);
    }
}

impl Held {
    /// Its quiet is over and it is still needed: about one look per tick, not millions.
    fn looks_calmly(&self) {
        std::thread::sleep(QUIET + Duration::from_millis(500));
        let before = self.asked.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(2));
        let looks = self.asked.load(Ordering::SeqCst) - before;
        assert!(looks < 20, "{looks} looks in two seconds");
        assert!(!self.left.load(Ordering::SeqCst));
    }
}

fn until(most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + most;
    while Instant::now() < end && !done() {
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

#[test]
fn a_service_in_use_beyond_its_quiet_waits_and_leaves_after_the_use() {
    let dir = std::env::temp_dir().join(format!("ultar-held-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let socket = dir.join("bus.sock");
    let who = Identity::new("system.held").unwrap();
    let auth = TokenIdentity::new().with_token("system.held", who);
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&socket, Arc::new(auth))
        .start()
        .unwrap();
    std::env::set_var(IDLE_ENV, QUIET.as_secs().to_string());
    let held = Held::default();
    held.works.store(true, Ordering::SeqCst);
    let service = held.clone();
    let args = CommonArgs {
        bus: socket,
        log_socket: None,
        token_file: None,
        allow_root: true,
        options: BTreeMap::new(),
    };
    let life = Lifecycle::new();
    let runs = std::thread::spawn(move || {
        let token = Secret::from_bytes(b"system.held".to_vec()).ok();
        serve::run(&args, token, &life, &Logger::discard(), &|| {}, service).is_ok()
    });
    assert!(until(QUIET, || held.asked.load(Ordering::SeqCst) > 0));
    held.looks_calmly();
    // the helper is done, but now it is in use itself
    held.used.store(true, Ordering::SeqCst);
    held.works.store(false, Ordering::SeqCst);
    held.looks_calmly();
    // the use ends: a whole quiet later it has left by itself
    held.used.store(false, Ordering::SeqCst);
    let since = Instant::now();
    assert!(until(QUIET * 3, || runs.is_finished()));
    assert!(runs.join().unwrap() && held.left.load(Ordering::SeqCst));
    assert!(
        since.elapsed() >= QUIET - Duration::from_secs(2),
        "too soon"
    );
    drop(broker);
    let _ = std::fs::remove_dir_all(&dir);
}
