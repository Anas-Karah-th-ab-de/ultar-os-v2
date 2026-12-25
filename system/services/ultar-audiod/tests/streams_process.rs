//! The real `ultar-audiod` tells which apps hold a stream (`audio.streams`, for the
//! launcher's light sleep): a program on the socket all apps from other systems share is
//! named by its own launcher id – the sound server knows it from the connection's user id
//! and the launcher's list –, a system service is not named, and the report comes once at
//! the start and then only when the set changes. Real sockets, real bus, real process.

use std::os::unix::fs::MetadataExt;
use std::time::Duration;
use ultar_audio_stream::{Class, Direction, Hello, Stream};
use ultar_bus::messages::audio::AudioStreams;
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::TypedSubscription;
use ultar_svckit::testkit::{wait_until, World, WAIT};

const CHAT: &str = "foreign.apk-chat";

const POLICY: &str = r#"
[[rule]]
identity = "system.audiod"
register = ["audio"]
publish = ["audio.state", "audio.mic", "audio.mic_state", "audio.streams"]
subscribe = ["settings.changed", "session.state", "account.removed"]
call = ["settings.get", "launcher.list"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]
subscribe = ["audio.streams"]

[[rule]]
identity = "system.mediad"
call = ["audio.play"]

[[rule]]
identity = "app.foreign"
call = ["audio.play"]
"#;

/// The next report within the wait, if one comes.
fn next(reports: &TypedSubscription<AudioStreams>) -> Option<Vec<String>> {
    let report = reports.recv_timeout(WAIT).ok()?;
    assert!(report.is_valid());
    Some(report.apps)
}

#[test]
fn the_apps_behind_the_streams_are_told_by_their_launcher_ids() {
    let world = World::new("streams", POLICY, &["system.audiod", "system.launcher"]);
    let (sockets, card) = (world.subdir("sock"), world.subdir("card"));
    let (play, capture) = (card.join("play.pcm"), card.join("capture.pcm"));
    std::fs::write(&play, b"").unwrap();
    std::fs::write(&capture, b"").unwrap();
    // the launcher lists one app from another system; it runs as the user of this test
    let me = std::fs::metadata(&play).unwrap().uid();
    world.serve("system.launcher", "launcher", move |request| {
        let chat = AppStatus {
            app: CHAT.into(),
            uid: me,
            profile: "app.foreign".into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes: None,
        };
        let _ = request.respond::<List>(|_| Ok(ListReply { apps: vec![chat] }));
    });
    let launcher = world.client("system.launcher");
    let reports = launcher.subscribe::<AudioStreams>().unwrap();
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
    argv.extend(["--streams", "system.mediad,app.foreign:profile"]);
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-audiod"), "system.audiod", &argv);
    // said once at the start: nobody plays
    assert_eq!(next(&reports), Some(Vec::new()));
    let media = Hello::new(Class::Media, Direction::Play, 48_000, 2);
    // a system service plays: it is no app, nothing is told
    let system = sockets.join("system.mediad.sock");
    assert!(wait_until(WAIT, || Stream::connect(&system, media).is_ok()));
    // the app opens a stream (let in once the launcher's list arrived): its own id
    let shared = sockets.join("app.foreign/sound.sock");
    let mut stream = None;
    assert!(wait_until(WAIT, || {
        stream = Stream::connect(&shared, media).ok();
        stream.is_some()
    }));
    assert_eq!(next(&reports), Some(vec![CHAT.to_owned()]));
    // a second stream of the same app: the set is the same, nothing is told
    let second = Stream::connect(&shared, media).unwrap();
    assert!(reports.recv_timeout(Duration::from_millis(700)).is_err());
    drop(second);
    assert!(reports.recv_timeout(Duration::from_millis(700)).is_err());
    // closed
    drop(stream);
    assert_eq!(next(&reports), Some(Vec::new()));
}
