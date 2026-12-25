//! The camera app records the sound of its videos only with the person's word (OFFEN-PLAN 4.1c,
//! the owner's decision of 21.12.2026). The real `ultar-audiod` asks the system dialog once
//! (`audio.prepare_mic` → `sysdialog.permission`, microphone) and refuses the app's recording
//! stream until the answer is yes: "no" and no answer allow nothing, "this time" ends with the
//! app's streams, "always" is kept and asked no more. Without the policy's `app.camera.mic` the
//! app may not record at all and the person is never asked (Gegenprobe). Real sockets, real bus,
//! real process; the launcher and the system dialog are stand-ins.

use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_audio_stream::{Class, ConnectError, Direction, Hello, Status, Stream};
use ultar_bus::messages::audio::{AudioOutcome, ForgetMic, MicApps, PrepareMic};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, PermissionReply};
use ultar_bus::Client;
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const BASE: &str = r#"
[[rule]]
identity = "system.audiod"
register = ["audio"]
publish = ["audio.state", "audio.mic", "audio.mic_state", "audio.streams"]
subscribe = ["settings.changed", "session.state", "account.removed"]
call = ["settings.get", "launcher.list", "sysdialog.permission"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.camera"
call = ["audio.prepare_mic"]

[[rule]]
identity = "app.settings"
call = ["audio.mic_apps", "audio.forget_mic"]
"#;

const MIC: &str = r#"
[[rule]]
identity = "app.camera.mic"
call = ["audio.capture"]
"#;

/// What the stand-in dialog answers next, and how often it was asked.
type Answer = Arc<Mutex<Option<Decision>>>;

struct Bench {
    world: World,
    sockets: std::path::PathBuf,
    answer: Answer,
    asked: Arc<AtomicUsize>,
    _daemon: Daemon,
}

/// The launcher (it lists the camera app, running as `me`) and the system dialog (it answers what
/// the test sets, and counts) as stand-ins.
fn stand_ins(world: &World, me: u32) -> (Answer, Arc<AtomicUsize>) {
    // the camera app runs as the user of this test
    world.serve("system.launcher", "launcher", move |request| {
        let camera = AppStatus {
            app: "camera".into(),
            uid: me,
            profile: "system".into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes: None,
        };
        let _ = request.respond::<List>(|_| Ok(ListReply { apps: vec![camera] }));
    });
    let answer: Answer = Arc::new(Mutex::new(None));
    let asked = Arc::new(AtomicUsize::new(0));
    let (a, n) = (answer.clone(), asked.clone());
    world.serve("system.sysdialog", "sysdialog", move |request| {
        let ask = request.decode::<AskPermission>().unwrap();
        assert_eq!(ask.permission, Permission::Microphone);
        assert_eq!(
            (ask.app_id.as_str(), ask.app_name.as_str()),
            ("camera", "app.camera")
        );
        n.fetch_add(1, Ordering::SeqCst);
        match *a.lock().unwrap() {
            Some(decision) => {
                let _ = request.reply(&PermissionReply { decision });
            }
            // nobody answers in time: the dialog's own safe answer
            None => {
                let _ = request.reply(&PermissionReply {
                    decision: Decision::Deny,
                });
            }
        }
    });
    (answer, asked)
}

impl Bench {
    fn start(tag: &str, policy: &str) -> Bench {
        let world = World::new(
            tag,
            policy,
            &[
                "system.audiod",
                "system.launcher",
                "system.sysdialog",
                "system.settingsd",
                "app.camera",
                "app.settings",
            ],
        );
        let (sockets, card) = (world.subdir("sock"), world.subdir("card"));
        let (play, capture) = (card.join("play.pcm"), card.join("capture.pcm"));
        std::fs::write(&play, b"").unwrap();
        std::fs::write(&capture, vec![0u8; 4 << 20]).unwrap();
        let (answer, asked) = stand_ins(&world, std::fs::metadata(&play).unwrap().uid());
        let paths = [
            ("--state", world.subdir("state")),
            ("--root", world.subdir("root")),
            ("--play-file", play),
            ("--capture-file", capture),
            ("--policy", world.policy_file()),
            ("--stream-dir", sockets.clone()),
        ];
        let mut argv: Vec<&str> = Vec::new();
        for (key, path) in &paths {
            argv.extend([*key, path.to_str().unwrap()]);
        }
        argv.extend(["--streams", "app.camera:launcher"]);
        let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-audiod"), "system.audiod", &argv);
        Bench {
            world,
            sockets,
            answer,
            asked,
            _daemon: daemon,
        }
    }

    fn camera(&self) -> Client {
        self.world.client("app.camera")
    }

    /// The app asks for the microphone, the person answers `decision`.
    fn prepare(&self, decision: Decision) -> bool {
        *self.answer.lock().unwrap() = Some(decision);
        let reply = self
            .camera()
            .call(&PrepareMic {}, Duration::from_secs(10))
            .unwrap();
        reply.allowed
    }

    fn record(&self) -> Result<Stream, ConnectError> {
        let hello = Hello::new(Class::Media, Direction::Capture, 48_000, 1);
        Stream::connect(&self.sockets.join("app.camera.sock"), hello)
    }

    /// Recording is refused by the sound server's rights (not merely a closed connection).
    fn refused(&self) -> bool {
        matches!(self.record(), Err(ConnectError::Refused(Status::Denied)))
    }
}

#[test]
fn the_camera_records_only_after_a_yes_in_the_system_dialog() {
    let b = Bench::start("cammic", &format!("{BASE}{MIC}"));
    // let in once the launcher named its user id; before any yes it may not record
    assert!(
        wait_until(WAIT * 2, || b.refused()),
        "never let in or never refused"
    );
    // no: still refused, and asked again at the next recording
    assert!(!b.prepare(Decision::Deny));
    assert!(b.refused());
    assert_eq!(b.asked.load(Ordering::SeqCst), 1);
    // this time: it records, and the microphone's sound comes back
    assert!(b.prepare(Decision::AllowOnce));
    assert_eq!(b.asked.load(Ordering::SeqCst), 2);
    let mut stream = None;
    assert!(wait_until(WAIT, || {
        stream = b.record().ok();
        stream.is_some()
    }));
    let mut got = Vec::new();
    let mut stream = stream.unwrap();
    assert!(wait_until(WAIT, || {
        let _ = stream.pull(&mut got);
        !got.is_empty()
    }));
    // its stream ended: "this time" is over
    drop(stream);
    assert!(wait_until(WAIT, || b.refused()), "this time did not end");
    // always: records, and the next recording asks nobody
    assert!(b.prepare(Decision::AllowAlways));
    assert_eq!(b.asked.load(Ordering::SeqCst), 3);
    let first = b.record();
    assert!(first.is_ok());
    drop(first);
    assert!(b.prepare(Decision::Deny), "always is kept");
    assert_eq!(
        b.asked.load(Ordering::SeqCst),
        3,
        "asked although allowed always"
    );
    assert!(b.record().is_ok());
}

/// Gegenprobe: without `app.camera.mic` in the policy the camera never records and the person
/// is never asked, whatever it calls.
#[test]
fn without_the_policy_rule_the_camera_never_records() {
    let b = Bench::start("cammic-no", BASE);
    assert!(
        wait_until(WAIT * 2, || b.refused()),
        "never let in or never refused"
    );
    assert!(!b.prepare(Decision::AllowAlways));
    assert_eq!(
        b.asked.load(Ordering::SeqCst),
        0,
        "asked for an app that may not record"
    );
    assert!(b.refused());
}

/// OFFEN-PLAN 4.1c: "always" is taken back in Settings › Apps – the list names the camera, taking
/// it back ends a recording that runs, the next recording is refused and asks again.
#[test]
fn always_is_taken_back_in_settings_and_a_running_recording_ends() {
    let b = Bench::start("cammic-back", &format!("{BASE}{MIC}"));
    assert!(
        wait_until(WAIT * 2, || b.refused()),
        "never let in or never refused"
    );
    assert!(b.prepare(Decision::AllowAlways));
    let settings = b.world.client("app.settings");
    let listed = settings.call(&MicApps {}, Duration::from_secs(5)).unwrap();
    assert_eq!(listed.apps, ["camera"]);
    let mut stream = b.record().unwrap();
    let forget = ForgetMic {
        app: "camera".into(),
    };
    let reply = settings.call(&forget, Duration::from_secs(5)).unwrap();
    assert_eq!(reply.outcome, AudioOutcome::Done);
    // the running recording ends: the stream is closed by the sound server
    let mut got = Vec::new();
    assert!(
        wait_until(WAIT, || stream.pull(&mut got).is_err()),
        "still recording"
    );
    assert!(b.refused());
    let listed = settings.call(&MicApps {}, Duration::from_secs(5)).unwrap();
    assert!(listed.apps.is_empty());
    // the next recording asks the person again
    assert!(!b.prepare(Decision::Deny));
    assert_eq!(b.asked.load(Ordering::SeqCst), 2);
    // the camera itself cannot take anybody's microphone back (bus policy)
    assert!(b.camera().call(&forget, Duration::from_secs(2)).is_err());
}

/// OFFEN-PLAN 11.12: the master switch `privacy.microphone` of the Privacy page. Off, a running
/// recording ends, a new one is refused and nobody is asked, although the person once said
/// "always"; on again, that answer counts again (counter-check).
#[test]
fn the_privacy_switch_takes_the_microphone_from_every_app() {
    use ultar_bus::messages::settings::{Changed, SettingValue};
    let b = Bench::start("cammic-switch", &format!("{BASE}{MIC}"));
    assert!(wait_until(WAIT * 2, || b.refused()), "never let in");
    assert!(b.prepare(Decision::AllowAlways));
    let mut stream = b.record().unwrap();
    let settings = b.world.client("system.settingsd");
    let switch = |on: bool| Changed {
        key: "privacy.microphone".into(),
        value: SettingValue::Flag(on),
    };
    settings.publish(&switch(false)).unwrap();
    let mut got = Vec::new();
    assert!(
        wait_until(WAIT, || stream.pull(&mut got).is_err()),
        "still recording"
    );
    assert!(b.refused());
    assert!(!b.prepare(Decision::AllowAlways));
    assert_eq!(b.asked.load(Ordering::SeqCst), 1, "asked in vain");
    settings.publish(&switch(true)).unwrap();
    assert!(wait_until(WAIT, || b.record().is_ok()), "still off");
}

/// The switch as it is stored counts from the start of the service, not only a change.
#[test]
fn a_switch_stored_as_off_is_off_after_a_restart() {
    use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
    let b = Bench::start("cammic-stored", &format!("{BASE}{MIC}"));
    assert!(wait_until(WAIT * 2, || b.refused()), "never let in");
    assert!(b.prepare(Decision::AllowAlways));
    assert!(b.record().is_ok());
    // the settings service comes up after the sound server and is asked again
    b.world.serve("system.settingsd", "settings", |request| {
        let get = request.decode::<Get>().unwrap();
        let off = get.key == "privacy.microphone";
        let value = off.then_some(SettingValue::Flag(false));
        let _ = request.respond::<Get>(|_| Ok(GetReply { value }));
    });
    assert!(wait_until(WAIT * 2, || b.refused()), "the stored switch");
}
