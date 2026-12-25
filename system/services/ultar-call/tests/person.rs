//! One person at a time (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`), over a real bus:
//! the list of calls, the blocked numbers and how calls ring are those of the person in front;
//! a person who leaves ends their calls, an emergency call goes on; a removed account leaves
//! nothing.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::call::{
    Block, Blocked, CallState, Cellular, Dial, End, Log, PhonePrefs, Prefs, RingTone, SetPrefs,
    Way,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{
    Broker, Client, ClientOptions, FixedIdentity, Identity, Policy, TypedSubscription,
};
use ultar_call::fake::{FakeAudio, FakeControl, FakeLine, ManualClock};
use ultar_call::service::Service;
use ultar_call::session::Session;

const WAIT: Duration = Duration::from_secs(10);

struct Rig {
    _broker: Broker,
    app: Client,
    line: FakeControl,
    states: TypedSubscription<CallState>,
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The service with its folder at `<dir>/calls`.
fn rig(dir: PathBuf) -> Rig {
    let path = dir.join("bus.sock");
    let auth = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&path, auth)
        .start()
        .unwrap();
    let connect = |name: &str| Client::connect(&path, ClientOptions::named(name)).unwrap();
    let (fake, line) = FakeLine::new(&[Way::Cellular(1)]);
    line.set_cellular(Cellular::Ready, &[1]);
    let session = Session::new(
        vec![Box::new(fake)],
        Box::new(FakeAudio::new(&[])),
        Box::new(ManualClock::default()),
    );
    let tick = Duration::from_millis(5);
    let mut service = Service::new(connect("calld"), session, tick).unwrap();
    assert_eq!(service.keep_below(&dir.join("calls")), 0);
    let stop = Arc::new(AtomicBool::new(false));
    let ends = Arc::clone(&stop);
    let worker = std::thread::spawn(move || {
        while !ends.load(Ordering::SeqCst) {
            service.step().unwrap();
        }
    });
    let app = connect("phone");
    let states = app.subscribe::<CallState>().unwrap();
    let rig = Rig {
        _broker: broker,
        app,
        line,
        states,
        dir,
        stop,
        worker: Some(worker),
    };
    rig.until(|s| s.lines.cellular == Cellular::Ready);
    rig
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ucall-people-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("calls")).unwrap();
    dir
}

impl Rig {
    fn until(&self, wanted: impl Fn(&CallState) -> bool) -> CallState {
        loop {
            let state = self.states.recv_timeout(WAIT).unwrap();
            if wanted(&state) {
                return state;
            }
        }
    }

    fn in_front(&self, user: Option<&str>) {
        let state = SessionState {
            user: user.map(str::to_owned),
            signed_in: user.into_iter().map(str::to_owned).collect(),
        };
        self.app.publish(&state).unwrap();
        // the service looks once per turn: two answers later it has seen it
        for _ in 0..2 {
            self.numbers();
        }
    }

    /// The list of calls, newest first.
    fn numbers(&self) -> Vec<String> {
        let log = Log { missed_only: false };
        let entries = self.app.call(&log, WAIT).unwrap().entries;
        entries.into_iter().map(|e| e.number).collect()
    }

    /// Calls `number`, which answers.
    fn call(&self, number: &str) {
        let dial = Dial {
            way: Way::Cellular(1),
            number: number.into(),
            video: false,
        };
        self.app.call(&dial, WAIT).unwrap();
        self.line.connect(self.line.last_dial().unwrap());
        self.until(|s| s.calls.iter().any(|c| c.active_since_ms.is_some()));
    }

    /// Somebody calls and gives up.
    fn missed(&self, number: &str) {
        let key = self.line.ring(Way::Cellular(1), number, None);
        self.until(|s| !s.calls.is_empty());
        self.line.end(key, End::Remote);
        self.until(|s| s.calls.is_empty());
    }

    fn prefs(&self) -> PhonePrefs {
        self.app.call(&Prefs {}, WAIT).unwrap().prefs
    }

    fn blocked(&self) -> Vec<String> {
        self.app.call(&Blocked {}, WAIT).unwrap().numbers
    }
}

fn kept(dir: &Path, name: &str) -> bool {
    dir.join("calls/people").join(name).exists()
}

#[test]
fn nobody_sees_the_calls_of_somebody_else() {
    let dir = folder("list");
    // what the device had before people were told apart is the first one's
    let old = dir.join("calls/calls.log");
    let (mut before, _) = ultar_call::calllog::CallLog::open(&old);
    before.block("0955", true).unwrap();
    let r = rig(dir.clone());
    assert_eq!(r.blocked(), ["0955"], "a device without accounts");
    r.in_front(Some("anna"));
    assert_eq!(r.blocked(), ["0955"]);
    assert!(!old.exists(), "it is hers now");
    let soft = PhonePrefs {
        tone: RingTone::Soft,
        ..r.prefs()
    };
    r.app.call(&SetPrefs { prefs: soft }, WAIT).unwrap();
    // she leaves during a call: it ends, and the list says it only to her
    r.call("0911111");
    r.in_front(None);
    let state = r.until(|s| s.calls.is_empty());
    assert!(state.ended.is_none(), "{state:?}");
    assert!(r.numbers().is_empty() && r.blocked().is_empty());
    // nobody is there: a number she blocked does not ring, another call waits for whoever comes
    r.line.ring(Way::Cellular(1), "09 55", None);
    r.missed("0922222");
    r.in_front(Some("bert"));
    assert_eq!(r.numbers(), ["0922222"]);
    assert!(r.blocked().is_empty() && r.prefs().tone != RingTone::Soft);
    let (number, on) = ("0966".to_owned(), true);
    r.app.call(&Block { number, on }, WAIT).unwrap();
    // directly back to her
    r.in_front(Some("anna"));
    assert_eq!(r.numbers(), ["0911111"]);
    assert_eq!((r.blocked(), r.prefs()), (vec!["0955".to_owned()], soft));
    // his account is removed: nothing of his stays
    assert!(kept(&dir, "bert"));
    let names = vec!["bert".to_owned(), "../people/anna".to_owned()];
    r.app.publish(&RemovedAccounts { names }).unwrap();
    r.in_front(None);
    assert!(!kept(&dir, "bert") && kept(&dir, "anna"));
}

#[test]
fn an_emergency_call_goes_on_when_the_person_leaves() {
    let r = rig(folder("sos"));
    r.in_front(Some("anna"));
    r.call("112");
    r.in_front(None);
    r.in_front(Some("bert"));
    let now = r.app.call(&ultar_bus::messages::call::Snapshot {}, WAIT);
    let calls = now.unwrap().calls;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].number, "112");
}
