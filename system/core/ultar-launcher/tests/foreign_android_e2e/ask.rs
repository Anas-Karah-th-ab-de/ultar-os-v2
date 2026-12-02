//! Stage 8 of the Android end to end: a test app asks for permissions while it runs
//! (`tools/foreign/android-ultar/testapp`, in Downloads as `ask.apk` when the SDK was
//! there to build it). The person's answer comes from the test's system dialog, the
//! notification goes to the test's notification service.

use super::*;
use ultar_bus::messages::foreign::{AndroidState, SetAndroid};
use ultar_bus::messages::notify::{Body, Dismiss, NoteOutcome, NoteReply, Post, PostReply};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, PermissionReply};
use ultar_bus::TextArg;

/// The test app's id and the file it writes.
pub(super) const ID: &str = "foreign.apk-asktest";
const FILE: &str = "asktest.txt";

/// What the system dialog was asked for, and what the person answers.
pub(super) static ASKED: Mutex<Vec<(String, Permission)>> = Mutex::new(Vec::new());
static DECISION: Mutex<Decision> = Mutex::new(Decision::Deny);
/// What the notification service was asked to show.
static POSTED: Mutex<Vec<Post>> = Mutex::new(Vec::new());
/// Whether the recording of the allowed app was checked (the area has the sound path).
static MIC: Mutex<bool> = Mutex::new(false);

/// The dialog's part: answers a permission question (`false`: not one).
pub(super) fn answer_permission(request: &ultar_bus::IncomingRequest) -> Option<PermissionReply> {
    let ask = request.decode::<AskPermission>().ok()?;
    ASKED.lock().unwrap().push((ask.app_id, ask.permission));
    Some(PermissionReply {
        decision: *DECISION.lock().unwrap(),
    })
}

/// A notification service that records what it is asked to show.
fn notifications(world: &World, stop: Arc<AtomicBool>) {
    let client = client(world, "system.notifyd");
    let endpoint = client.register("notify").unwrap();
    std::thread::spawn(move || {
        let _keep = client;
        let mut next = 1;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if let Ok(post) = request.decode::<Post>() {
                POSTED.lock().unwrap().push(post);
                let _ = request.reply(&PostReply { id: next });
                next += 1;
            } else if request.decode::<Dismiss>().is_ok() {
                let _ = request.reply(&NoteReply {
                    outcome: NoteOutcome::Done,
                });
            }
        }
    });
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if meta.is_dir() {
            if let Some(found) = find(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
    }
    None
}

/// Runs the app until it wrote "end ok"; what it wrote.
fn run(env: &Env) -> String {
    let home = env.world.path(&format!("appdata/{ID}"));
    if let Some(old) = find(&home, FILE) {
        std::fs::remove_file(old).unwrap();
    }
    env.run.launcher.start(ID, Role::Ui, None).unwrap();
    let deadline = Instant::now() + WINDOW_WAIT;
    let wrote = loop {
        let text = find(&home, FILE).and_then(|f| std::fs::read_to_string(f).ok());
        if let Some(text) = text.filter(|t| t.contains("end ok")) {
            break text;
        }
        if Instant::now() > deadline {
            let log = std::fs::read_to_string(home.join("app.log")).unwrap_or_default();
            let tail: String = log.lines().rev().take(60).collect::<Vec<_>>().join("\n");
            panic!("the test app did not finish; app.log (last lines first):\n{tail}");
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = env.run.launcher.stop(ID, Role::Ui);
    assert!(common::wait_until_ok(|| {
        let apps = env.run.launcher.list();
        apps.iter()
            .find(|a| a.app == ID)
            .is_some_and(|a| a.instances.iter().all(|i| i.pid == 0))
    }));
    wrote
}

fn state(env: &Env, word: &str) -> AndroidState {
    let apps = call(&env.settings, &List {}).apps;
    let app = apps.iter().find(|a| a.id == ID).expect("listed");
    app.android
        .iter()
        .find(|p| p.word == word)
        .unwrap_or_else(|| panic!("{word} not declared: {:?}", app.android))
        .state
}

/// The person allows: asked once, for notifications only – the camera cannot be reached by
/// Android apps on this version (no question, refused), text messages never.
fn allowed(env: &Env) {
    *DECISION.lock().unwrap() = Decision::AllowAlways;
    let wrote = run(env);
    let lines: Vec<&str> = wrote.lines().collect();
    assert_eq!(
        [&lines[..4], &lines[5..]].concat(),
        [
            "before false",
            "result 7 0 -1 -1 0 0",
            "after true",
            "enabled true",
            "end ok"
        ],
        "{wrote}"
    );
    // the microphone was allowed: the app recorded (what, when the area has the sound path)
    assert!(lines[4].starts_with("mic "), "{wrote}");
    *MIC.lock().unwrap() = sound::recorded(lines[4]);
    assert_eq!(
        *ASKED.lock().unwrap(),
        vec![
            (ID.to_owned(), Permission::Notifications),
            (ID.to_owned(), Permission::Phone),
            (ID.to_owned(), Permission::Microphone)
        ]
    );
    assert_eq!(state(env, "notifications"), AndroidState::Granted);
    assert_eq!(state(env, "camera"), AndroidState::NotAsked);
    assert_eq!(state(env, "phone"), AndroidState::Granted);
    assert_eq!(state(env, "microphone"), AndroidState::Granted);
    assert!(common::wait_until_ok(|| !POSTED.lock().unwrap().is_empty()));
    let post = POSTED.lock().unwrap()[0].clone();
    assert_eq!(post.app_id, ID);
    assert_eq!(
        post.title.args,
        vec![TextArg::Verbatim("Ultar test".into())]
    );
    assert_eq!(post.body, Body::Verbatim("مرحبا 1".into()));
}

/// Taken back in the settings: refused at once, and the app is not asked for again.
fn taken_back(env: &Env) {
    let taken = call(
        &env.settings,
        &SetAndroid {
            id: ID.into(),
            word: "notifications".into(),
            allow: false,
        },
    );
    assert_eq!(taken.outcome, Outcome::Done);
    POSTED.lock().unwrap().clear();
    let wrote = run(env);
    assert!(wrote.starts_with("before false\nresult 7 -1 -1 -1 0 0\nafter false\nenabled false\n"));
    assert_eq!(
        ASKED.lock().unwrap().len(),
        3,
        "a refusal is not asked again"
    );
    assert!(
        POSTED.lock().unwrap().is_empty(),
        "no notification without it"
    );
}

/// 8. permissions asked while the app runs
pub(super) fn permissions(env: &Env) {
    if !env.at.downloads.join("ask.apk").is_file() {
        println!("FOREIGN-ANDROID: permissions SKIPPED (no ask.apk: no Android SDK to build it)");
        return;
    }
    notifications(&env.world, Arc::clone(&env.run.stop));
    let seen = env.inspect("ask.apk");
    assert_eq!(
        seen.asks,
        vec!["camera", "microphone", "notifications", "phone"],
        "{seen:?}"
    );
    assert_eq!(seen.not_granted, vec!["sms"]);
    env.run.authorize.store(true, Ordering::SeqCst);
    let done = env.end(env.install("ask.apk"));
    assert_eq!(done.step, Step::Done, "{done:?}");
    assert_eq!(done.apps, vec![ID.to_owned()]);
    assert_eq!(state(env, "notifications"), AndroidState::NotAsked);

    allowed(env);
    taken_back(env);
    let gone = call(
        &env.settings,
        &Remove {
            id: ID.into(),
            keep_data: false,
        },
    );
    assert_eq!(gone.outcome, Outcome::Done);
    let mic = if *MIC.lock().unwrap() {
        "the allowed app recorded the sound server's microphone"
    } else {
        "microphone allowed, recording NOT checked (no ULTAR_FOREIGN_SOUND_BIN)"
    };
    println!("FOREIGN-ANDROID: permissions ok (asked once, notification shown, taken back; {mic})");
}
