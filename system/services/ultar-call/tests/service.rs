//! The call service over a real bus: requests, typed errors, retained state, hostile payloads.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use ultar_bus::messages::call::{
    Answer, CallError, CallInfo, CallState, Cellular, Dial, Direction, Emergency, Hangup, Hold,
    Log, Media, Mute, Others, Phase, Snapshot, Ultar, Way,
};
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy, TextArg,
};
use ultar_call::fake::{FakeAudio, FakeControl, FakeLine, ManualClock};
use ultar_call::service::{share_question, Service};
use ultar_call::session::Session;

const WAIT: Duration = Duration::from_secs(10);

struct Rig {
    _broker: Broker,
    app: Client,
    line: FakeControl,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    path: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            w.join().unwrap();
        }
    }
}

fn rig(tag: &str) -> Rig {
    let path = std::env::temp_dir().join(format!("ucall-{}-{tag}.sock", std::process::id()));
    let auth = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&path, auth)
        .start()
        .unwrap();
    let (fake, line) = FakeLine::new(&[Way::Ultar, Way::Cellular(1)]);
    line.set_ultar(Ultar::Ready, Some("UOS-1111-2222"));
    line.set_cellular(Cellular::Ready, &[1]);
    let session = Session::new(
        vec![Box::new(fake)],
        Box::new(FakeAudio::new(&[
            ultar_bus::messages::call::Output::Earpiece,
        ])),
        Box::new(ManualClock::default()),
    );
    let bus = Client::connect(&path, ClientOptions::named("calld")).unwrap();
    let mut service = Service::new(bus, session, Duration::from_millis(5)).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let worker = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            service.step().unwrap();
        }
    });
    let app = Client::connect(&path, ClientOptions::named("phone")).unwrap();
    Rig {
        _broker: broker,
        app,
        line,
        stop,
        worker: Some(worker),
        path,
    }
}

fn wait_state(app: &Client, f: impl Fn(&CallState) -> bool) -> CallState {
    let sub = app.subscribe::<CallState>().unwrap();
    loop {
        let st = sub.recv_timeout(WAIT).unwrap();
        if f(&st) {
            return st;
        }
    }
}

fn service_error(e: BusError) -> Option<CallError> {
    match e {
        BusError::Remote(ErrorCode::Service(c)) => CallError::from_code(c),
        _ => None,
    }
}

#[test]
fn incoming_answer_hold_hangup_over_the_bus() {
    let r = rig("flow");
    wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
    r.line.ring(Way::Cellular(1), "0933", Some("سامر"));
    let st = wait_state(&r.app, |s| s.calls.len() == 1);
    let id = st.calls[0].id;
    assert_eq!(st.calls[0].phase, Phase::Ringing);
    r.app
        .call(
            &Answer {
                id,
                others: Others::Hold,
            },
            WAIT,
        )
        .unwrap();
    r.app.call(&Mute { on: true }, WAIT).unwrap();
    r.app.call(&Hold { id, on: true }, WAIT).unwrap();
    let st = r.app.call(&Snapshot, WAIT).unwrap();
    assert_eq!(st.calls[0].phase, Phase::Held);
    assert!(st.audio.muted);
    r.app.call(&Hangup { id }, WAIT).unwrap();
    let st = wait_state(&r.app, |s| s.calls.is_empty());
    assert!(st.ended.is_some());
    let log = r.app.call(&Log { missed_only: false }, WAIT).unwrap();
    assert_eq!(log.entries.len(), 1);
}

#[test]
fn typed_errors_and_hostile_payloads() {
    let r = rig("errors");
    wait_state(&r.app, |s| s.lines.cellular == Cellular::Ready);
    let err = r.app.call(&Hangup { id: 42 }, WAIT).unwrap_err();
    assert_eq!(service_error(err), Some(CallError::UnknownCall));
    let dial = Dial {
        way: Way::Ultar,
        number: "no number".into(),
        video: false,
    };
    let err = r.app.call(&dial, WAIT).unwrap_err();
    assert_eq!(service_error(err), Some(CallError::BadNumber));
    // Garbage and unknown methods are answered, the service keeps working.
    let garbage: Vec<u8> = (0..64u8).map(|i| i.wrapping_mul(37)).collect();
    let res: Result<(), BusError> = r.app.request::<Vec<u8>, ()>("call", "dial", &garbage, WAIT);
    assert!(res.is_err());
    let res: Result<(), BusError> = r.app.request::<(), ()>("call", "nope", &(), WAIT);
    assert!(matches!(
        res,
        Err(BusError::Remote(ErrorCode::UnknownMethod))
    ));
    let ok = Dial {
        way: Way::Cellular(1),
        number: "112".into(),
        video: false,
    };
    assert!(r.app.call(&ok, WAIT).is_ok());
}

/// A settings stand-in on the rig's bus: answers `settings.get` with `value`.
fn settings_stand_in(path: &std::path::Path, value: Arc<std::sync::Mutex<SettingValue>>) -> Client {
    let settings = Client::connect(path, ClientOptions::named("settingsd")).unwrap();
    let endpoint = settings.register("settings").unwrap();
    thread::spawn(move || loop {
        match endpoint.recv_timeout(Duration::from_millis(20)) {
            Ok(req) => {
                let _ = req.respond::<Get>(|_| {
                    Ok(GetReply {
                        value: Some(value.lock().unwrap().clone()),
                    })
                });
            }
            Err(BusError::Timeout) => {}
            Err(_) => return,
        }
    });
    settings
}

/// Places an emergency call and reads the number it dialed.
fn emergency_number(app: &Client) -> String {
    let reply = app.call(&Emergency {}, WAIT).unwrap();
    let st = app.call(&Snapshot, WAIT).unwrap();
    let number = st
        .calls
        .iter()
        .find(|c| c.id == reply.id)
        .unwrap()
        .number
        .clone();
    app.call(&Hangup { id: reply.id }, WAIT).unwrap();
    number
}

/// Waits until an emergency call dials `want`.
fn until_number(app: &Client, want: &str) {
    let start = std::time::Instant::now();
    loop {
        let n = emergency_number(app);
        if n == want {
            return;
        }
        assert!(start.elapsed() < WAIT, "emergency number stuck at {n}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// call.emergency: the service dials the number it read from the settings itself
/// (the request carries none), follows changes at runtime, falls back to 112 for an
/// invalid value, and fails when the mobile way is not available.
#[test]
fn emergency_calls_the_configured_number_and_follows_changes() {
    let r = rig("emergency");
    wait_state(&r.app, |s| s.lines.cellular == Cellular::Ready);
    let value = Arc::new(std::sync::Mutex::new(SettingValue::Text("999".into())));
    let settings = settings_stand_in(&r.path, value.clone());
    let tell = |text: &str| {
        *value.lock().unwrap() = SettingValue::Text(text.into());
        settings
            .publish(&Changed {
                key: "emergency.number".into(),
                value: SettingValue::Text(text.into()),
            })
            .unwrap();
    };
    // The start read brings 999 (until then the default 112).
    until_number(&r.app, "999");
    // A runtime change is followed; an invalid value falls back to 112.
    tell("110");
    until_number(&r.app, "110");
    tell("not-a-number");
    until_number(&r.app, "112");
    // Without the mobile way the call fails (the lock screen shows the reason).
    r.line.set_cellular(Cellular::NoModem, &[]);
    wait_state(&r.app, |s| s.lines.cellular == Cellular::NoModem);
    let err = r.app.call(&Emergency {}, WAIT).unwrap_err();
    assert!(matches!(
        service_error(err),
        Some(CallError::Unavailable(_))
    ));
}

/// A system dialog stand-in on the rig's bus: answers `sysdialog.permission` with `decision`
/// and keeps every question.
fn sysdialog_stand_in(
    path: &std::path::Path,
    decision: ultar_bus::messages::sysdialog::Decision,
    asked: Arc<std::sync::Mutex<Vec<ultar_bus::messages::sysdialog::AskPermission>>>,
) -> Client {
    use ultar_bus::messages::sysdialog::{AskPermission, PermissionReply};
    let dialog = Client::connect(path, ClientOptions::named("sysdialog")).unwrap();
    let endpoint = dialog.register("sysdialog").unwrap();
    thread::spawn(move || loop {
        match endpoint.recv_timeout(Duration::from_millis(20)) {
            Ok(req) => {
                let _ = req.respond::<AskPermission>(|ask| {
                    asked.lock().unwrap().push(ask);
                    Ok(PermissionReply { decision })
                });
            }
            Err(BusError::Timeout) => {}
            Err(_) => return,
        }
    });
    dialog
}

/// OFFEN-PLAN 7.11: sharing the screen starts only after the person said yes in the system
/// dialog, asked by the call service (naming who would see the screen); a no keeps it off.
#[test]
fn sharing_the_screen_waits_for_the_system_dialog() {
    use ultar_bus::messages::call::Share;
    use ultar_bus::messages::sysdialog::{Decision, Permission};
    for (tag, decision, shared) in [
        ("share-no", Decision::Deny, false),
        ("share-yes", Decision::AllowOnce, true),
    ] {
        let r = rig(tag);
        let asked = Arc::default();
        let _dialog = sysdialog_stand_in(&r.path, decision, Arc::clone(&asked));
        wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
        r.line.ring(Way::Ultar, "UOS-3333-4444", Some("ليلى"));
        let st = wait_state(&r.app, |s| s.calls.len() == 1);
        let id = st.calls[0].id;
        r.app
            .call(
                &Answer {
                    id,
                    others: Others::Hold,
                },
                WAIT,
            )
            .unwrap();
        r.app.call(&Share { id, on: true }, WAIT).unwrap();
        let start = std::time::Instant::now();
        while asked.lock().unwrap().is_empty() {
            assert!(start.elapsed() < WAIT, "nobody asked");
            thread::sleep(Duration::from_millis(10));
        }
        {
            let asked = asked.lock().unwrap();
            assert_eq!(asked[0].permission, Permission::ScreenShare);
            assert_eq!(asked[0].app_name, "app.phone");
            let reason = asked[0].reason.clone().unwrap();
            assert_eq!(reason.key, "dialog.permission.call_share");
            assert_eq!(reason.args, [ultar_bus::TextArg::Verbatim("ليلى".into())]);
        }
        if shared {
            wait_state(&r.app, |s| s.calls.iter().any(|c| c.media.sharing));
        } else {
            thread::sleep(Duration::from_millis(200));
            let st = r.app.call(&Snapshot, WAIT).unwrap();
            assert!(!st.calls[0].media.sharing, "no: not shared");
        }
    }
}

/// Who would see the screen is called by the name in a contact, which may be anybody's card.
#[test]
fn the_question_about_the_screen_hides_nothing_in_a_name() {
    let call = |name: &str| CallInfo {
        id: 1,
        way: Way::Ultar,
        direction: Direction::Outgoing,
        number: "UOS-1".into(),
        name: Some(name.into()),
        phase: Phase::Active,
        media: Media::default(),
        encrypted: true,
        active_since_ms: None,
        safety: None,
        key_changed: false,
    };
    let who = |name| share_question(&call(name)).reason.unwrap().args;
    let strange = TextArg::Verbatim("Mama\u{FFFD}\u{FFFD}".into());
    assert_eq!(who("Mama\u{200B}\u{202E}"), [strange]);
    assert_eq!(who("أحمد"), [TextArg::Verbatim("أحمد".into())]);
}
