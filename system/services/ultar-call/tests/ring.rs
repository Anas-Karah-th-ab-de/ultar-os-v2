//! How calls ring, over a real bus: the preferences are kept, a ringing call plays the tone
//! until it is answered, "Do not disturb" holds the tone back as the preferences say, the
//! blocked numbers can be listed and set free, a ringing call vibrates through the power
//! service while it rings (OFFEN-PLAN 11.11).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use ultar_bus::messages::call::{
    Answer, Block, Blocked, CallState, Cellular, Decline, Others, PhonePrefs, Prefs, QuietCalls,
    RingTest, RingTone, SetPrefs, Ultar, Way,
};
use ultar_bus::messages::power::{Vibrate, VibrateReply};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_call::buzz::{FEEDBACK_MS, PULSE_MS};
use ultar_call::fake::{FakeAudio, FakeControl, FakeLine, ManualClock};
use ultar_call::ring::{OpenSink, RingSink};
use ultar_call::service::{Service, DND_KEY};
use ultar_call::session::Session;

const WAIT: Duration = Duration::from_secs(10);

struct Heard(Arc<Mutex<Vec<i16>>>);

impl RingSink for Heard {
    fn push(&mut self, samples: &[i16]) -> bool {
        self.0.lock().unwrap().extend_from_slice(samples);
        true
    }
}

struct Rig {
    /// Stopped before the directory with its socket goes.
    broker: Option<Broker>,
    app: Client,
    line: FakeControl,
    heard: Arc<Mutex<Vec<i16>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    dir: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            w.join().unwrap();
        }
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig(tag: &str) -> Rig {
    let dir = std::env::temp_dir().join(format!("ucall-ring-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bus.sock");
    let auth = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&path, auth)
        .start()
        .unwrap();
    let (fake, line) = FakeLine::new(&[Way::Ultar, Way::Cellular(1)]);
    line.set_ultar(Ultar::Ready, Some("UOS-1111-2222"));
    line.set_cellular(Cellular::Ready, &[1]);
    let mut session = Session::new(
        vec![Box::new(fake)],
        Box::new(FakeAudio::new(&[
            ultar_bus::messages::call::Output::Earpiece,
        ])),
        Box::new(ManualClock::default()),
    );
    session.with_log_file(&dir.join("calls"));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = heard.clone();
    let open: OpenSink = Box::new(move || Ok(Box::new(Heard(h.clone())) as Box<dyn RingSink>));
    let bus = Client::connect(&path, ClientOptions::named("calld")).unwrap();
    let mut service = Service::new(bus, session, Duration::from_millis(5))
        .unwrap()
        .with_ringer(Some(open), Some(dir.join("call-prefs")));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let worker = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            service.step().unwrap();
        }
    });
    let app = Client::connect(&path, ClientOptions::named("phone")).unwrap();
    Rig {
        broker: Some(broker),
        app,
        line,
        heard,
        stop,
        worker: Some(worker),
        dir,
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

fn heard(r: &Rig) -> usize {
    r.heard.lock().unwrap().len()
}

/// True when the tone grows within half a second.
fn sounding(r: &Rig) -> bool {
    let before = heard(r);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        if heard(r) > before {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_ringing_call_plays_the_tone_until_it_is_answered() {
    let r = rig("plays");
    wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
    assert!(!sounding(&r));
    r.line.ring(Way::Cellular(1), "0933", None);
    let st = wait_state(&r.app, |s| s.calls.len() == 1);
    assert!(sounding(&r), "no ringtone while the call rings");
    let loud = r
        .heard
        .lock()
        .unwrap()
        .iter()
        .any(|s| s.unsigned_abs() > 1000);
    assert!(loud);
    r.app
        .call(
            &Answer {
                id: st.calls[0].id,
                others: Others::Hold,
            },
            WAIT,
        )
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    assert!(!sounding(&r), "the tone goes on after the answer");
}

#[test]
fn preferences_are_kept_and_do_not_disturb_holds_the_tone_back() {
    let r = rig("quiet");
    wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
    let kept = r.app.call(&Prefs, WAIT).unwrap();
    assert_eq!(kept.prefs, PhonePrefs::default());
    assert!(!kept.can_vibrate, "no power service: no motor");
    let quiet = PhonePrefs {
        tone: RingTone::Soft,
        quiet: QuietCalls::Nobody,
        other_devices: false,
        vibrate: false,
    };
    r.app.call(&SetPrefs { prefs: quiet }, WAIT).unwrap();
    assert_eq!(r.app.call(&Prefs, WAIT).unwrap().prefs, quiet);
    assert_eq!(ultar_call::ring::load(&r.dir.join("call-prefs")), quiet);
    // "Do not disturb" on: the call shows, the tone stays off
    let settings =
        Client::connect(&r.dir.join("bus.sock"), ClientOptions::named("settingsd")).unwrap();
    settings
        .publish(&Changed {
            key: DND_KEY.to_owned(),
            value: SettingValue::Flag(true),
        })
        .unwrap();
    thread::sleep(Duration::from_millis(200));
    r.line.ring(Way::Cellular(1), "0944", None);
    let st = wait_state(&r.app, |s| s.calls.len() == 1);
    assert!(!sounding(&r), "the tone plays despite do not disturb");
    r.app.call(&Decline { id: st.calls[0].id }, WAIT).unwrap();
    wait_state(&r.app, |s| s.calls.is_empty());
    // everyone may ring: the next call is heard
    let everyone = PhonePrefs {
        quiet: QuietCalls::Everyone,
        ..quiet
    };
    r.app.call(&SetPrefs { prefs: everyone }, WAIT).unwrap();
    r.line.ring(Way::Cellular(1), "0955", None);
    wait_state(&r.app, |s| s.calls.len() == 1);
    assert!(sounding(&r));
}

#[test]
fn a_ring_test_plays_and_blocked_numbers_can_be_set_free() {
    let r = rig("test");
    wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
    r.app
        .call(
            &RingTest {
                tone: RingTone::Digital,
            },
            WAIT,
        )
        .unwrap();
    assert!(sounding(&r));
    r.app
        .call(
            &RingTest {
                tone: RingTone::Silent,
            },
            WAIT,
        )
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    assert!(!sounding(&r));
    for n in ["0955", "+963 11 555"] {
        r.app
            .call(
                &Block {
                    number: n.to_owned(),
                    on: true,
                },
                WAIT,
            )
            .unwrap();
    }
    let list = r.app.call(&Blocked, WAIT).unwrap().numbers;
    assert_eq!(list.len(), 2, "{list:?}");
    r.app
        .call(
            &Block {
                number: list[0].clone(),
                on: false,
            },
            WAIT,
        )
        .unwrap();
    let list = r.app.call(&Blocked, WAIT).unwrap().numbers;
    assert_eq!(list.len(), 1);
    assert!(!list.iter().any(|n| n == "0955"));
}

/// A power service with a motor: records every `power.vibrate` it gets.
fn motor(r: &Rig) -> Arc<Mutex<Vec<u32>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let power = Client::connect(&r.dir.join("bus.sock"), ClientOptions::named("powerd")).unwrap();
    let endpoint = power.register("power").unwrap();
    let s = seen.clone();
    let stop = r.stop.clone();
    thread::spawn(move || {
        let _power = power;
        while !stop.load(Ordering::SeqCst) {
            match endpoint.recv_timeout(Duration::from_millis(20)) {
                Ok(request) => {
                    let _ = request.respond::<Vibrate>(|v| {
                        s.lock().unwrap().push(v.ms);
                        Ok(VibrateReply { present: true })
                    });
                }
                Err(ultar_bus::BusError::Timeout) => {}
                Err(_) => break,
            }
        }
    });
    seen
}

fn pulses(seen: &Arc<Mutex<Vec<u32>>>, ms: u32) -> usize {
    seen.lock().unwrap().iter().filter(|m| **m == ms).count()
}

#[test]
fn a_ringing_call_vibrates_until_it_is_answered_and_turning_it_on_is_felt() {
    let r = rig("vibrate");
    let seen = motor(&r);
    wait_state(&r.app, |s| s.lines.ultar == Ultar::Ready);
    assert!(r.app.call(&Prefs, WAIT).unwrap().can_vibrate);
    // the silent tone still vibrates
    let silent = PhonePrefs {
        tone: RingTone::Silent,
        ..PhonePrefs::default()
    };
    r.app.call(&SetPrefs { prefs: silent }, WAIT).unwrap();
    r.line.ring(Way::Cellular(1), "0933", None);
    let st = wait_state(&r.app, |s| s.calls.len() == 1);
    let start = Instant::now();
    while pulses(&seen, PULSE_MS) == 0 && start.elapsed() < WAIT {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(pulses(&seen, PULSE_MS), 1, "{:?}", seen.lock().unwrap());
    assert!(!sounding(&r), "the silent tone sounds");
    r.app
        .call(
            &Answer {
                id: st.calls[0].id,
                others: Others::Hold,
            },
            WAIT,
        )
        .unwrap();
    let start = Instant::now();
    while seen.lock().unwrap().last() != Some(&0) && start.elapsed() < WAIT {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        seen.lock().unwrap().last(),
        Some(&0),
        "the pulse is not cut"
    );
    // off, then on again: one short pulse to feel it
    let off = PhonePrefs {
        vibrate: false,
        ..silent
    };
    r.app.call(&SetPrefs { prefs: off }, WAIT).unwrap();
    assert_eq!(pulses(&seen, FEEDBACK_MS), 0);
    r.app.call(&SetPrefs { prefs: silent }, WAIT).unwrap();
    assert_eq!(pulses(&seen, FEEDBACK_MS), 1);
}
