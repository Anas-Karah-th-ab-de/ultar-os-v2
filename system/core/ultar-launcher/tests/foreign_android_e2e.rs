//! End to end on Linux (root, real cells): an Android app (APK) of the person through
//! `ultar-foreign` and the launcher, with the shipped bus policy, started by the Android
//! runtime of the Linux area (ATL) and shown on a headless Weston.
//!
//! `tools/foreign/android-e2e.sh` sets:
//!
//! * `ULTAR_FOREIGN_RUNTIME` – the area with the component "Android apps"
//!   (`tools/foreign/make-android-runtime.sh`; copied here, the original stays)
//! * `ULTAR_FOREIGN_APKS` – a directory with `app.apk` (the test app), and its variants
//!   `arm.apk` (only ARM code), `tampered.apk` (one byte changed), `other.apk` (the same
//!   package from another signer), `old.apk` (JAR signing only), `unsigned.apk`
//! * `ULTAR_FOREIGN_APP` – `<package> <id> <label>` of the test app
//! * `ULTAR_FOREIGN_BIN` – `target/…/ultar-foreign`
//! * `ULTAR_FOREIGN_WESTON` – the `weston` program (headless, pixman, debug)
//! * `ULTAR_FOREIGN_SHOT` – `shot.sh SOCKET PNG`: takes a screenshot, says whether it shows
//!   more than an empty desktop (exit 0)
//! * `ULTAR_FOREIGN_SHOT_OUT` – where the screenshot is kept
//!
//! Without them (or without root) the test says so and passes.

#[path = "foreign_android_e2e/ask.rs"]
mod ask;
mod common;
#[path = "foreign_android_e2e/sound.rs"]
mod sound;

use common::{root, Collector, World, WAIT};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::{
    Choices, Failure, Inspect, InspectOutcome, Inspected, Install, InstallFrom, InstallOutcome,
    List, Outcome, Progress, Refusal, Remove, RuntimeState, Source, Step,
};
use ultar_bus::messages::launcher::Role;
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::{Broker, Call, Client, ClientOptions, FixedIdentity, Identity, Policy, Text};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::Launcher;
use ultar_service::{Lifecycle, StopCause};

const JOB_WAIT: Duration = Duration::from_secs(600);
/// ATL's first start (ART, the app's classes) is slow on a software renderer.
const WINDOW_WAIT: Duration = Duration::from_secs(300);
/// Where the area keeps the Android apps.
const APPS: &str = "opt/ultar-android/apps";

fn shipped_policy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/bus-policy.toml")
}

const IDENTITIES: [&str; 6] = [
    "system.launcher",
    "system.foreign",
    "system.sysdialog",
    "system.notifyd",
    "app.files",
    "app.settings",
];

fn socket(world: &World, identity: &str) -> PathBuf {
    world.path(&format!("{identity}.sock"))
}

fn broker(world: &World) -> Broker {
    let mut builder = Broker::builder(Policy::load(&shipped_policy()).unwrap());
    for identity in IDENTITIES {
        let fixed = Arc::new(FixedIdentity::new(Identity::new(identity).unwrap()));
        builder = builder.listen(&socket(world, identity), fixed);
    }
    builder.start().unwrap()
}

fn client(world: &World, identity: &str) -> Client {
    Client::connect(&socket(world, identity), ClientOptions::named(identity)).unwrap()
}

fn call<C: Call>(client: &Client, message: &C) -> C::Reply {
    client.call(message, WAIT).unwrap()
}

fn dialog(world: &World, stop: Arc<AtomicBool>) -> (Arc<AtomicBool>, Arc<Mutex<Vec<Text>>>) {
    let client = client(world, "system.sysdialog");
    let endpoint = client.register("sysdialog").unwrap();
    let authorize = Arc::new(AtomicBool::new(false));
    let asked: Arc<Mutex<Vec<Text>>> = Arc::default();
    let (a, q) = (Arc::clone(&authorize), Arc::clone(&asked));
    std::thread::spawn(move || {
        let _keep = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            let Ok(question) = request.decode::<Authenticate>() else {
                if let Some(reply) = ask::answer_permission(&request) {
                    let _ = request.reply(&reply);
                }
                continue;
            };
            q.lock().unwrap().push(question.action);
            let result = if a.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let _ = request.reply(&AuthenticateReply::plain(result));
        }
    });
    (authorize, asked)
}

fn end_of(progress: &ultar_bus::TypedSubscription<Progress>, job: u64) -> Progress {
    let deadline = Instant::now() + JOB_WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "job {job} did not end");
        let Ok(p) = progress.recv_timeout(left) else {
            continue;
        };
        if p.job == job && matches!(p.step, Step::Done | Step::Cancelled | Step::Failed(_)) {
            return p;
        }
    }
}

fn started(outcome: InstallOutcome) -> u64 {
    match outcome {
        InstallOutcome::Started(job) => job,
        other => panic!("{other:?}"),
    }
}

fn sha256(path: &Path) -> String {
    let out = Command::new("sha256sum").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The stand-in for the Wayland bridge: looks around the cell, then runs the app with the
/// test's headless Weston as its display.
fn probe_script(world: &World, wayland: &Path, package: &str) -> String {
    format!(
        r#"#!/bin/sh
out="$HOME/probe.txt"
: >"$out"
r() {{ echo "$1 $2" >>"$out"; }}
r args "$*"
r uid "$(id -u)"
for p in /usr/bin/ultar-probe /{APPS}/{package}/ultar-probe /{APPS}/{package}/lib/ultar-probe /opt/ultar-android/bin/ultar-probe; do
  if touch "$p" 2>/dev/null; then r write-area "FAIL:$p"; fi
done
r write-area done
if cat "{secret}" >/dev/null 2>&1; then r host-secret FAIL; else r host-secret hidden; fi
r net "$(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' ' | tr '\n' ' ')"
r caps "$(grep CapEff /proc/self/status | tr -s '\t ' ' ' | cut -d' ' -f2)"
r nnp "$(grep NoNewPrivs /proc/self/status | tr -s '\t ' ' ' | cut -d' ' -f2)"
r devices "$(find /dev \( -type c -o -type b \) -printf '%f ' 2>/dev/null)"
r id-files "$(ls /etc/machine-id /var/lib/dbus/machine-id 2>/dev/null | while read -r f; do printf '%s=%s ' "$f" "$(wc -c <"$f")"; done)"
if printf '#!/bin/sh\necho x\n' >"$HOME/exec-probe" && chmod +x "$HOME/exec-probe" && "$HOME/exec-probe" >/dev/null 2>&1; then r home-exec FAIL; else r home-exec refused; fi
rm -f "$HOME/exec-probe"
if [ -S /.ultar-camera/camera.sock ]; then r camera-dir bound; else r camera-dir missing; fi
if touch /.ultar-camera/probe 2>/dev/null; then r camera-write FAIL; else r camera-write refused; fi
if [ -x /.ultar/ultar-sound ]; then
  head -c 19200 /dev/zero | /.ultar/ultar-sound play --rate 48000 --channels 2
  r sound "$?"
fi
r end ok
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
export WAYLAND_DISPLAY="{wayland}" GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1
shift
# the output stays the launcher's (lines "@ultar …" are passed on); a copy for the test
"$@" 2>>"$HOME/app.log" | tee -a "$HOME/app.log"
"#,
        secret = world.path("secret").display(),
        wayland = wayland.display(),
    )
}

fn line<'a>(probe: &'a str, key: &str) -> &'a str {
    probe
        .lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(' ')))
        .unwrap_or_else(|| panic!("{key} missing in\n{probe}"))
}

fn wait_file(path: &Path, text: &str) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(t) = std::fs::read_to_string(path) {
            if t.contains(text) {
                return t;
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} has no {text}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A headless Weston whose socket the app's cell reaches (the test's shared directory).
fn weston(program: &str, dir: &Path) -> (Child, PathBuf) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let child = Command::new(program)
        .args([
            "--backend=headless",
            "--renderer=pixman",
            "--width=1024",
            "--height=768",
            "--socket=wayland-e2e",
            "--idle-time=0",
            "--debug",
        ])
        .env("XDG_RUNTIME_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            std::fs::File::create(dir.with_extension("log")).unwrap(),
        ))
        .spawn()
        .unwrap();
    let sock = dir.join("wayland-e2e");
    assert!(
        common::wait_until_ok(|| sock.exists()),
        "weston did not start (see {})",
        dir.with_extension("log").display()
    );
    // the app runs as its own user: it may use the socket, nothing else in the directory
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o711)).unwrap();
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o666)).unwrap();
    (child, sock)
}

#[path = "foreign_android_e2e/setup.rs"]
mod setup;
use setup::{set_up, variables, Env};

/// 1. read in the inspection cell: what it is, who signed it, what it never gets
fn inspected(env: &Env) {
    let i = env.inspect("app.apk");
    assert_eq!(
        (i.source, i.name.as_str()),
        (Source::Apk, env.app.label.as_str()),
        "{i:?}"
    );
    assert!(i.installable && !i.verified && i.refusal.is_none(), "{i:?}");
    let (fingerprint, signer) = i.signer.split_once(' ').unwrap_or((&i.signer, ""));
    assert_eq!(fingerprint.len(), 64, "{i:?}");
    assert_eq!(i.publisher, signer);
    println!(
        "FOREIGN-ANDROID: inspected ok ({} {}, signer {} \"{}\" unverified, network suggested: {:?}, never granted: {:?})",
        i.name, i.version, fingerprint, signer, i.suggested.network, i.not_granted
    );
}

/// 2. refused before anything happens; 3. "cancelled" installs nothing
fn refusals(env: &Env) {
    for (file, refusal) in [
        ("arm", Refusal::NeedsArm),
        ("tampered", Refusal::BadSignature),
        ("old", Refusal::OldSignature),
        ("unsigned", Refusal::Unsigned),
    ] {
        let r = env.inspect(&format!("{file}.apk"));
        assert_eq!(r.refusal, Some(refusal), "{file}: {r:?}");
        assert!(!r.installable, "{file}");
        let job = env.install(&format!("{file}.apk"));
        assert_eq!(env.end(job).step, Step::Failed(Failure::Damaged), "{file}");
    }
    assert_eq!(env.asked(), 0, "a refused file asks nobody");
    assert!(!env.placed().exists());
    println!("FOREIGN-ANDROID: refusals ok (ARM only, changed, JAR signing only, unsigned)");

    let job = env.install("app.apk");
    assert_eq!(env.end(job).step, Step::Cancelled);
    assert!(!env.placed().exists());
    assert_eq!(
        env.run.asked.lock().unwrap()[0].key,
        "foreign.confirm.install"
    );
    println!("FOREIGN-ANDROID: cancelled ok");
}

/// 4. confirmed: placed read-only in the area, registered as app.foreign; the app's uid
fn installed(env: &Env) -> u32 {
    env.run.authorize.store(true, Ordering::SeqCst);
    let done = env.end(env.install("app.apk"));
    assert_eq!(done.step, Step::Done, "{done:?}");
    assert_eq!(done.apps, vec![env.app.id.clone()]);
    let placed = env.placed().join("base.apk");
    assert_eq!(sha256(&placed), sha256(&env.at.downloads.join("app.apk")));
    let meta = std::fs::metadata(&placed).unwrap();
    assert_eq!(meta.permissions().mode() & 0o7777, 0o644);
    assert_eq!(std::os::unix::fs::MetadataExt::uid(&meta), 0);
    let listed = env.run.launcher.list();
    let entry = listed.iter().find(|a| a.app == env.app.id).unwrap();
    assert_eq!(entry.profile, "app.foreign");
    let uid = entry.uid;
    let apps = call(&env.settings, &List {}).apps;
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].choices,
        Choices::default(),
        "nothing granted unasked"
    );
    assert!(Path::new(&apps[0].icon).is_file(), "{:?}", apps[0]);
    println!("FOREIGN-ANDROID: installed ok ({}, uid {uid})", env.app.id);
    uid
}

/// 5. in its cell: what the probe in place of the bridge saw
fn in_its_cell(env: &Env, uid: u32) {
    env.run.launcher.start(&env.app.id, Role::Ui, None).unwrap();
    let probe = wait_file(&env.home().join("probe.txt"), "end ok");
    let run = format!(
        "-- /opt/ultar-android/bin/ultar-apk-run {} ",
        env.app.package
    );
    assert!(line(&probe, "args").starts_with(&run), "{probe}");
    assert_eq!(line(&probe, "uid"), uid.to_string());
    assert_eq!(line(&probe, "write-area"), "done", "{probe}");
    assert_eq!(line(&probe, "host-secret"), "hidden");
    let net = line(&probe, "net").trim();
    assert_eq!(net, "lo", "no network without the permission");
    assert_eq!(line(&probe, "caps"), "0000000000000000");
    assert_eq!(line(&probe, "nnp"), "1");
    // the camera service's directory (here: the test's) is in the cell of an Android app,
    // read-only; who gets pictures there is the camera service's decision, not the cell's
    assert_eq!(line(&probe, "camera-dir"), "bound", "{probe}");
    assert_eq!(line(&probe, "camera-write"), "refused", "{probe}");
    let exec = line(&probe, "home-exec");
    assert_eq!(exec, "refused", "the app's data is not executable");
    let devices: Vec<&str> = line(&probe, "devices").split_whitespace().collect();
    let allowed = ["null", "zero", "full", "random", "urandom", "tty", "ptmx"];
    assert!(devices.iter().all(|d| allowed.contains(d)), "{devices:?}");
    sound::heard(env, &probe, uid);
    let ids = line(&probe, "id-files");
    assert!(
        !ids.contains("=33"),
        "no machine identity in the area: {probe}"
    );
}

/// 5. … with its window on the display; native code stays in the area
fn window(env: &Env) {
    let d = &env.display;
    let deadline = Instant::now() + WINDOW_WAIT;
    let shown = loop {
        let ok = Command::new(&d.shot)
            .arg(&d.wayland)
            .arg(&d.shot_out)
            .status()
            .is_ok_and(|s| s.success());
        if ok || Instant::now() > deadline {
            break ok;
        }
        std::thread::sleep(Duration::from_secs(5));
    };
    let home = env.home();
    if !shown {
        let log = std::fs::read_to_string(home.join("app.log")).unwrap_or_default();
        let launcher = env.run.output.of(&env.app.id);
        eprintln!("--- app.log\n{log}\n--- launcher\n{launcher:?}");
    }
    assert!(shown, "no window of the app on the display");
    // the data has only a link to the native code
    assert_eq!(
        std::fs::read_link(home.join("android/base.apk_/lib")).unwrap(),
        Path::new("/").join(APPS).join(&env.app.package).join("lib")
    );
    println!("FOREIGN-ANDROID: window ok ({})", d.shot_out);
    let _ = env.run.launcher.stop(&env.app.id, Role::Ui);
}

/// 6. an update from another signer is refused before anyone is asked; the same signer is fine
fn update_rules(env: &Env) {
    let before = env.asked();
    let job = env.install("other.apk");
    assert_eq!(env.end(job).step, Step::Failed(Failure::SignerChanged));
    assert_eq!(env.asked(), before);
    let placed = env.placed().join("base.apk");
    assert_eq!(sha256(&placed), sha256(&env.at.downloads.join("app.apk")));
    let done = env.end(env.install("app.apk"));
    assert_eq!(done.step, Step::Done, "{done:?}");
    let same = vec![env.app.id.clone()];
    assert_eq!(done.apps, same, "the same app, updated in place");
    println!("FOREIGN-ANDROID: update rules ok");
}

/// 7. removal leaves nothing behind
fn removal(env: &Env) {
    let id = env.app.id.clone();
    let removed = call(
        &env.settings,
        &Remove {
            id,
            keep_data: false,
        },
    );
    assert_eq!(removed.outcome, Outcome::Done);
    assert!(common::wait_until_ok(|| !call(
        &env.settings,
        &RuntimeState {}
    )
    .busy));
    assert!(common::wait_until_ok(|| !env.placed().exists()));
    let listed = env.run.launcher.list();
    assert!(listed.iter().all(|a| !a.app.starts_with("foreign.")));
    assert!(call(&env.settings, &List {}).apps.is_empty());
    assert!(!env.home().exists());
    let empty = |d: &Path| std::fs::read_dir(d).unwrap().count() == 0;
    for d in ["icons", "inbox"] {
        assert!(empty(&env.at.foreign_root.join(d)), "{d}");
    }
    assert!(empty(&env.at.runtime.join(APPS)), "no app left in the area");
    println!("FOREIGN-ANDROID: removal ok");
}

fn shut_down(env: Env) {
    let Env {
        mut display,
        mut run,
        ..
    } = env;
    let _ = Command::new("kill")
        .args(["-TERM", &run.foreign.id().to_string()])
        .status();
    assert_eq!(run.foreign.wait().unwrap().code(), Some(0));
    let _ = display.compositor.kill();
    let _ = display.compositor.wait();
    run.stop.store(true, Ordering::SeqCst);
    run.life.request_stop(StopCause::Request);
    drop(run.broker);
    run.serving.join().unwrap();
}

#[test]
fn an_android_app_goes_in_shows_its_window_in_its_cell_and_leaves_without_trace() {
    let Some(vars) = variables() else {
        return;
    };
    let env = set_up(&vars);
    inspected(&env);
    refusals(&env);
    let uid = installed(&env);
    in_its_cell(&env, uid);
    window(&env);
    update_rules(&env);
    removal(&env);
    ask::permissions(&env);
    shut_down(env);
    println!("FOREIGN-ANDROID-E2E: ALLES OK");
}
