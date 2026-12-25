//! What the person is told when an Android app ended because its memory was used up
//! (OFFEN-PLAN 3.22), through the real `ultar-foreign` behind the real broker: the
//! launcher's line `ended memory` and the notification that follows, on a device whose
//! kernel has little room for the heap and on one with enough. The notification service is
//! a stand-in here.

use std::sync::{Arc, Mutex};
use ultar_bus::messages::foreign::AndroidLine;
use ultar_bus::messages::notify::{Body, Post, PostReply};
use ultar_bus::{Client, TextArg};
use ultar_foreign::state::{ApkFacts, AppRecord, State};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.foreign"
register = ["foreign"]
publish = ["foreign.progress", "foreign.changed"]
subscribe = ["session.state", "account.removed"]
call = ["notify.post", "notify.dismiss"]

[[rule]]
identity = "system.launcher"
call = ["foreign.android_line"]

[[rule]]
identity = "system.notifyd"
register = ["notify"]
"#;

const GAME: &str = "foreign.apk-game";

struct Scene {
    launcher: Client,
    posts: Arc<Mutex<Vec<Post>>>,
    _service: Daemon,
    _world: World,
}

/// The installed Android app.
fn game() -> AppRecord {
    AppRecord {
        id: GAME.into(),
        name: "Game".into(),
        names: Vec::new(),
        source: "apk".into(),
        package: "org.example.game".into(),
        entry: "org.example.game".into(),
        version: "1".into(),
        icon: String::new(),
        exec: ultar_foreign::apk::RUN.into(),
        args: Vec::new(),
        network: false,
        lan: false,
        folders: Vec::new(),
        microphone: false,
        apk: ApkFacts::default(),
    }
}

/// A device whose kernel says that `room` MiB of a process fit below 2 GiB.
fn device(tag: &str, room: &str) -> Scene {
    let world = World::new(
        tag,
        POLICY,
        &["system.foreign", "system.launcher", "system.notifyd"],
    );
    let root = world.subdir("foreign");
    let state = State {
        apps: vec![game()],
        ..State::default()
    };
    state.save(&root.join("state.toml")).unwrap();
    let file = world.dir.join("room");
    std::fs::write(&file, room).unwrap();
    let posts: Arc<Mutex<Vec<Post>>> = Arc::default();
    let seen = Arc::clone(&posts);
    world.serve("system.notifyd", "notify", move |request| {
        let _ = request.respond::<Post>(|post| {
            let mut posts = seen.lock().unwrap();
            posts.push(post);
            Ok(PostReply {
                id: posts.len() as u64,
            })
        });
    });
    let service = world.spawn(
        env!("CARGO_BIN_EXE_ultar-foreign"),
        "system.foreign",
        &[
            "--root",
            root.to_str().unwrap(),
            "--room",
            file.to_str().unwrap(),
        ],
    );
    let scene = Scene {
        launcher: world.client("system.launcher"),
        posts,
        _service: service,
        _world: world,
    };
    // the service is up once it answers a line
    assert!(wait_until(WAIT, || scene.line("query x").is_some()));
    scene
}

impl Scene {
    fn line(&self, line: &str) -> Option<String> {
        let call = AndroidLine {
            id: GAME.into(),
            line: line.into(),
        };
        self.launcher.call(&call, WAIT).ok().map(|r| r.answer)
    }

    /// The keys of the title and the body of the only notification there is.
    fn only_note(&self) -> (String, String) {
        assert!(wait_until(WAIT, || !self.posts.lock().unwrap().is_empty()));
        let posts = self.posts.lock().unwrap();
        assert_eq!(posts.len(), 1, "{posts:?}");
        assert_eq!(posts[0].app_id, GAME);
        assert_eq!(posts[0].title.args, vec![TextArg::Verbatim("Game".into())]);
        match &posts[0].body {
            Body::Localized(t) => (posts[0].title.key.clone(), t.key.clone()),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn little_memory_is_named_as_the_reason_where_the_device_has_little() {
    let s = device("foreign-memory-small", "252\n");
    // an app that was closed: nothing to tell
    assert_eq!(s.line("ended").as_deref(), Some("ok"));
    assert_eq!(s.line("ended memory").as_deref(), Some("ok"));
    assert_eq!(
        s.only_note(),
        (
            "foreign.android.memory".to_owned(),
            "foreign.android.memory.small".to_owned()
        )
    );
}

#[test]
fn a_device_with_enough_memory_names_the_limit_of_the_app() {
    let s = device("foreign-memory-usual", "1276\n");
    assert_eq!(s.line("ended memory").as_deref(), Some("ok"));
    assert_eq!(s.only_note().1, "foreign.android.memory.usual");
}
