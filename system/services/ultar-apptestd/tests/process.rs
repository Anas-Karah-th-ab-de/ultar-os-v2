//! The real `ultar-apptestd` with its cell on a bus with the shipped policy, a stand-in for the
//! system dialog and the practice target: nothing goes out before the administrator's yes, a
//! late yes counts for nothing, and a test belongs to the person in front.

#[path = "common/target.rs"]
mod target;

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use target::{Kind, Target};
use ultar_bus::messages::apptest::{
    AppToTest, End, Finding, Phase, ReadReport, Report, StartTest, Started, StopTest, TestState,
    ACTION,
};
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate};
use ultar_bus::{Call, Client, TypedSubscription};
use ultar_svckit::testkit::{dialog_answer, wait_until, Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
const OWN: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

struct Bench {
    world: World,
    _daemon: Daemon,
    settings: Client,
    states: TypedSubscription<TestState>,
    /// What the dialog was asked: who asks, and the words' arguments.
    dialogs: Arc<Mutex<Vec<(String, Vec<String>)>>>,
    /// The administrator says yes.
    yes: Arc<AtomicBool>,
    /// The dialog waits while this is set.
    hold: Arc<AtomicBool>,
}

fn bench(tag: &str) -> Bench {
    let names = [
        "system.apptestd",
        "system.sysdialog",
        "app.settings",
        "app.chat",
    ];
    let world = World::new(tag, SHIPPED, &names);
    let dialogs: Arc<Mutex<Vec<(String, Vec<String>)>>> = Arc::default();
    let (yes, hold) = (
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(false)),
    );
    let (seen, says, waits) = (dialogs.clone(), yes.clone(), hold.clone());
    world.serve("system.sysdialog", "sysdialog", move |request| {
        let ask = request.decode::<Authenticate>().unwrap();
        let subject = ask.subject.clone().unwrap();
        assert_eq!(subject.tool, ACTION);
        let words = subject
            .args
            .iter()
            .map(|(_, value)| value.clone())
            .collect();
        seen.lock().unwrap().push((ask.app_name.clone(), words));
        while waits.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let result = match says.load(Ordering::SeqCst) {
            true => AuthResult::Authorized,
            false => AuthResult::Cancelled,
        };
        let _ = request.reply(&dialog_answer(&ask, result));
    });
    let state = world.subdir("apptest");
    let cell = env!("CARGO_BIN_EXE_ultar-apptest-cell");
    let args = ["--state", state.to_str().unwrap(), "--cell", cell];
    world.person_in_front(Some("amal"));
    let settings = world.client("app.settings");
    let states = settings.subscribe().unwrap();
    let program = env!("CARGO_BIN_EXE_ultar-apptestd");
    let daemon = world.spawn(program, "system.apptestd", &args);
    let bench = Bench {
        settings,
        states,
        world,
        dialogs,
        yes,
        hold,
        _daemon: daemon,
    };
    bench.until(Phase::None);
    bench
}

/// The wish to test `target`, at the pace that is fastest.
fn wish(target: &Target) -> StartTest {
    StartTest {
        apps: vec![AppToTest {
            address: target.addr.to_string(),
            ports: String::new(),
        }],
        rate: 50,
        ..StartTest::default()
    }
}

impl Bench {
    fn call<C: Call>(&self, c: &C) -> C::Reply {
        self.settings.call(c, Duration::from_secs(10)).unwrap()
    }

    /// Waits for `phase` in the state told.
    fn until(&self, phase: Phase) -> TestState {
        let began = Instant::now();
        let mut last = None;
        while began.elapsed() < WAIT {
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(200)) {
                if state.phase == phase {
                    return state;
                }
                last = Some(state);
            }
        }
        panic!("never {phase:?}, last {last:?}");
    }

    fn report(&self) -> Report {
        self.call(&ReadReport {})
    }

    fn keys(&self) -> Vec<String> {
        self.report()
            .findings
            .into_iter()
            .map(|f| f.what.key)
            .collect()
    }
}

#[test]
fn nothing_goes_out_before_the_yes_and_the_report_names_what_was_found() {
    let b = bench("apptest-yes");
    let shop = Target::start((OWN, 0), Kind::Weak);
    b.hold.store(true, Ordering::SeqCst);
    assert_eq!(b.call(&wish(&shop)), Started::Asked);
    b.until(Phase::Asking);
    assert!(wait_until(WAIT, || b.dialogs.lock().unwrap().len() == 1));
    let asked = b.dialogs.lock().unwrap()[0].clone();
    let line = format!("127.0.0.1 (127.0.0.1) :{}", shop.addr.port());
    let words = [line.clone(), "50".into(), "2000".into(), "15".into()];
    assert_eq!(asked, ("app.settings".to_owned(), words.to_vec()));
    // one test at a time, and still nothing went out
    let second = b.call(&wish(&shop));
    assert!(matches!(second, Started::Refused(t) if t.key == "apptest.refused.busy"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(shop.asked().is_empty());
    b.hold.store(false, Ordering::SeqCst);
    let state = b.until(Phase::Ended(End::Done));
    let report = b.report();
    assert_eq!(
        (report.end, report.apps.as_slice()),
        (Some(End::Done), [line].as_slice())
    );
    assert!(report.at > 1_700_000_000 && report.sent > 10);
    assert_eq!(
        (state.sent, state.findings as usize),
        (report.sent, report.findings.len())
    );
    let exposed = |f: &Finding| f.what.key == "apptest.found.exposed";
    assert!(report.findings.iter().any(exposed), "{report:?}");
    assert!(
        report
            .findings
            .windows(2)
            .all(|w| w[0].weight >= w[1].weight),
        "weightiest first"
    );
    assert_eq!(report.journal.len(), report.sent as usize + 1);
}

#[test]
fn a_no_and_a_late_yes_start_nothing() {
    let b = bench("apptest-no");
    let shop = Target::start((OWN, 0), Kind::Weak);
    b.yes.store(false, Ordering::SeqCst);
    assert_eq!(b.call(&wish(&shop)), Started::Asked);
    b.until(Phase::Ended(End::Declined));
    // stopped while the administrator is still asked: their yes comes too late
    b.yes.store(true, Ordering::SeqCst);
    b.hold.store(true, Ordering::SeqCst);
    assert_eq!(b.call(&wish(&shop)), Started::Asked);
    assert!(b.call(&StopTest {}).ok);
    b.until(Phase::Ended(End::Stopped));
    b.hold.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(500));
    assert!(shop.asked().is_empty());
    assert_eq!(b.report(), Report::default());
    assert!(!b.call(&StopTest {}).ok, "nothing runs");
    // what cannot be read is said before anybody is asked
    let mut wrong = wish(&shop);
    wrong.apps[0].address = "ftp://shop.test".into();
    let why = b.call(&wrong);
    assert!(matches!(why, Started::Refused(t) if t.key == "apptest.refused.address"));
    wrong.apps[0].address = "https://nowhere.invalid".into();
    let why = b.call(&wrong);
    assert!(matches!(why, Started::Refused(t) if t.key == "apptest.refused.unknown"));
    assert_eq!(b.dialogs.lock().unwrap().len(), 2);
}

#[test]
fn a_test_and_its_report_are_the_persons_in_front() {
    let b = bench("apptest-person");
    let shop = Target::start((OWN, 0), Kind::Weak);
    b.call(&wish(&shop));
    b.until(Phase::Ended(End::Done));
    let hers = b.report();
    let slow = Target::start((OWN, 0), Kind::Mute);
    b.call(&wish(&slow));
    b.until(Phase::Running);
    b.world.person_in_front(Some("omar"));
    b.until(Phase::None);
    assert_eq!(b.report(), Report::default(), "nothing of hers");
    let connections = slow.asked().len();
    b.world.person_in_front(None);
    let nobody = b.call(&wish(&shop));
    assert!(matches!(nobody, Started::Refused(t) if t.key == "apptest.refused.person"));
    b.world.person_in_front(Some("amal"));
    b.until(Phase::Ended(End::Stopped));
    let after = b.report();
    assert!(after.at >= hers.at && after.end == Some(End::Stopped));
    assert_eq!(slow.asked().len(), connections, "it ended with her");
    // an account that is removed takes its report, its journal and its secret with it
    let kept = |name: &str| b.world.dir.join("apptest/people").join(name).exists();
    assert!(kept("amal") && kept("omar"));
    b.world.accounts_removed(&["omar"]);
    assert!(wait_until(WAIT, || !kept("omar")) && kept("amal"));
}

#[test]
fn an_app_starts_no_test_and_reads_no_report() {
    let b = bench("apptest-app");
    let shop = Target::start((OWN, 0), Kind::Weak);
    let app = b.world.client("app.chat");
    assert!(app.call(&wish(&shop), Duration::from_secs(5)).is_err());
    assert!(app.call(&ReadReport {}, Duration::from_secs(5)).is_err());
    assert!(app.subscribe::<TestState>().is_err());
    assert!(b.dialogs.lock().unwrap().is_empty());
    assert!(b.keys().is_empty());
}
