//! The real `ultar-mediad`: a player holds the session, the lock screen's buttons reach
//! it, an app cannot press buttons.

use std::time::Duration;
use ultar_bus::messages::media::{
    Button, Command, MediaOutcome, MediaState, Next, PlayPause, Release, Update,
};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.mediad"
register = ["media"]
publish = ["media.state", "media.command", "media.there"]
subscribe = ["mesh.state", "mesh.media_incoming", "mesh.media_pcm_in", "mesh.media_control",
             "mesh.media_progress", "session.state"]
call = ["mesh.media_open", "mesh.media_pcm", "mesh.media_ctl"]

[[rule]]
identity = "system.lock"
call = ["media.play_pause", "media.next", "media.previous", "media.system"]
subscribe = ["media.state"]

[[rule]]
identity = "app.*"
call = ["media.update", "media.release", "media.play_pause"]
subscribe = ["media.command"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

#[test]
fn the_lock_screen_controls_the_player() {
    let world = World::new(
        "media",
        POLICY,
        &["system.mediad", "system.lock", "app.music", "app.other"],
    );
    let policy = world.policy_file();
    let mut daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-mediad"),
        "system.mediad",
        &["--policy", policy.to_str().unwrap()],
    );
    let lock = world.client("system.lock");
    let music = world.client("app.music");
    let other = world.client("app.other");
    let state = lock.subscribe::<MediaState>().unwrap();
    let commands = music.subscribe::<Command>().unwrap();
    assert_eq!(
        call(&lock, &PlayPause {}).unwrap().outcome,
        MediaOutcome::NoPlayer
    );
    assert_eq!(state.recv_timeout(WAIT).unwrap(), MediaState::default());
    let up = Update {
        title: "Song".into(),
        artist: "Band".into(),
        playing: true,
        can_next: true,
        can_previous: false,
    };
    assert_eq!(call(&music, &up).unwrap().outcome, MediaOutcome::Done);
    assert!(wait_until(WAIT, || state
        .try_recv()
        .ok()
        .flatten()
        .is_some_and(|s| s
            .now
            .is_some_and(|n| n.player == "app.music"))));
    assert_eq!(call(&lock, &Next {}).unwrap().outcome, MediaOutcome::Done);
    let c = commands.recv_timeout(WAIT).unwrap();
    assert_eq!((c.player.as_str(), c.button), ("app.music", Button::Next));
    // An app may call play_pause (broker), the service does not let it press.
    assert_eq!(
        call(&other, &PlayPause {}).unwrap().outcome,
        MediaOutcome::Unsupported
    );
    assert_eq!(
        call(&other, &Release {}).unwrap().outcome,
        MediaOutcome::Unsupported
    );
    assert_eq!(
        call(&music, &Release {}).unwrap().outcome,
        MediaOutcome::Done
    );
    assert!(wait_until(WAIT, || state
        .try_recv()
        .ok()
        .flatten()
        .is_some_and(|s| s.now.is_none())));
    assert_eq!(daemon.terminate(), Some(0));
}

/// What one person played is not shown to the next (OFFEN-PLAN 1.6), at once and not only when
/// the player has been silent for its time.
#[test]
fn the_player_of_the_person_before_is_gone() {
    let world = World::new(
        "media-person",
        POLICY,
        &["system.mediad", "system.lock", "app.music"],
    );
    world.person_in_front(Some("anna"));
    let policy = world.policy_file();
    let args = ["--policy", policy.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-mediad"), "system.mediad", &args);
    let (lock, music) = (world.client("system.lock"), world.client("app.music"));
    let state = lock.subscribe::<MediaState>().unwrap();
    let plays = |title: &str| {
        let up = Update {
            title: title.into(),
            artist: "Band".into(),
            playing: true,
            can_next: false,
            can_previous: false,
        };
        assert_eq!(call(&music, &up).unwrap().outcome, MediaOutcome::Done);
    };
    let shows = |title: Option<&str>| {
        wait_until(Duration::from_secs(4), || {
            let news = state.try_recv().ok().flatten();
            news.is_some_and(|s| s.now.map(|n| n.title).as_deref() == title)
        })
    };
    plays("Her song");
    assert!(shows(Some("Her song")));
    world.person_in_front(None);
    assert!(shows(None), "her song is still shown");
    world.person_in_front(Some("bert"));
    plays("His song");
    assert!(shows(Some("His song")));
}
