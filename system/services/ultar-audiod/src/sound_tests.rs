//! Rights from the policy, the apps' user ids and the stream list of the sound server.

use super::*;

const POLICY: &str = r#"
[[rule]]
identity = "system.calld"
call = ["audio.call", "audio.capture"]

[[rule]]
identity = "system.voiced"
call = ["audio.capture", "audio.play"]

[[rule]]
identity = "system.mediad"
call = ["audio.play"]

[[rule]]
identity = "app.foreign.mic"
call = ["audio.capture"]

[[rule]]
identity = "app.web"
call = ["audio.play"]

[[rule]]
identity = "app.mesh"
call = ["audio.play", "audio.ring"]
"#;

#[test]
fn rights_come_from_the_bus_policy_and_nobody_records_by_default() {
    let p = Policy::from_toml_str(POLICY).unwrap();
    let calld = rights_of(&p, "system.calld");
    assert!(calld.call && calld.capture && !calld.play && !calld.ring);
    let voiced = rights_of(&p, "system.voiced");
    assert!(voiced.capture && voiced.play && !voiced.call);
    let web = rights_of(&p, "app.web");
    assert!(web.play && !web.capture && !web.call && !web.ring);
    assert!(rights_of(&p, "app.mesh").ring);
    assert_eq!(rights_of(&p, "app.unknown"), Rights::default());
    assert_eq!(rights_of(&p, "not an identity"), Rights::default());
}

#[test]
fn an_app_gets_its_user_id_from_the_launcher_and_loses_it_when_removed() {
    use ultar_bus::messages::launcher::AppStatus;
    let p = Policy::from_toml_str(POLICY).unwrap();
    let dir = std::path::Path::new("/run/ultar/audio");
    let l = listeners(dir, "app.browser:launcher,system.calld:829", &p).unwrap();
    assert_eq!(l[0].app.as_deref(), Some("browser"));
    assert_eq!(l[0].uid.load(Ordering::Relaxed), NO_UID);
    assert_eq!(l[1].app, None);
    assert!(listeners(dir, "system.calld:launcher", &p).is_err());
    let slots = vec![("browser".to_owned(), l[0].uid.clone())];
    let app = |id: &str, uid: u32| AppStatus {
        app: id.into(),
        uid,
        profile: "app.standard".into(),
        version: "1".into(),
        instances: Vec::new(),
        size_bytes: None,
    };
    fill_slots(&slots, &[app("files", 20_001), app("browser", 20_007)]);
    assert_eq!(l[0].uid.load(Ordering::Relaxed), 20_007);
    fill_slots(&slots, &[app("files", 20_001)]);
    assert_eq!(l[0].uid.load(Ordering::Relaxed), NO_UID);
}

#[test]
fn the_apps_of_a_profile_are_its_members_and_only_while_installed() {
    use ultar_bus::messages::launcher::AppStatus;
    let p = Policy::from_toml_str(POLICY).unwrap();
    let dir = std::path::Path::new("/run/ultar/audio");
    let l = listeners(dir, "app.foreign:profile,system.calld:829", &p).unwrap();
    assert_eq!(l[0].path, dir.join("app.foreign/sound.sock"));
    assert_eq!(l[0].uid.load(Ordering::Relaxed), NO_UID);
    let (profile, members) = l[0].profile.clone().unwrap();
    assert_eq!(profile, "app.foreign");
    assert!(
        members.lock().unwrap().is_empty(),
        "nobody before the launcher answered"
    );
    assert!(l[1].profile.is_none());
    assert!(listeners(dir, "system.calld:profile", &p).is_err());
    let app = |id: &str, uid: u32, profile: &str| AppStatus {
        app: id.into(),
        uid,
        profile: profile.into(),
        version: "1".into(),
        instances: Vec::new(),
        size_bytes: None,
    };
    let slots = vec![(profile, members.clone())];
    fill_members(
        &slots,
        &[
            app("files", 20_001, "app.standard"),
            app("foreign.apk-chat", 20_007, "app.foreign"),
            app("foreign.deb-player", 20_009, "app.foreign"),
        ],
    );
    assert_eq!(*members.lock().unwrap(), vec![20_007, 20_009]);
    fill_members(&slots, &[app("files", 20_001, "app.standard")]);
    assert!(
        members.lock().unwrap().is_empty(),
        "removed apps are no members"
    );
    // the microphone: possible by the policy, and then only for the apps the person allowed
    assert!(!l[0].rights.capture && l[1].mic.is_none());
    let mics = vec![("app.foreign".to_owned(), l[0].mic.clone().unwrap())];
    let all = [
        app("chat", 20_001, "app.standard"),
        app("foreign.apk-chat", 20_007, "app.foreign"),
        app("foreign.deb-player", 20_009, "app.foreign"),
    ];
    fill_mics(&mics, &all, &["foreign.apk-chat".into(), "chat".into()]);
    assert_eq!(*mics[0].1.lock().unwrap(), vec![20_007], "only its profile");
    fill_mics(&mics, &all, &[]);
    assert!(mics[0].1.lock().unwrap().is_empty(), "taken back");
}

#[test]
fn the_stream_list_is_checked() {
    let p = Policy::from_toml_str(POLICY).unwrap();
    let dir = std::path::Path::new("/run/ultar/audio");
    let l = listeners(dir, "system.calld:829,app.web", &p).unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].uid.load(Ordering::Relaxed), 829);
    assert_ne!(
        l[1].uid.load(Ordering::Relaxed),
        829,
        "without one it is the service's own"
    );
    assert_eq!(l[0].mode, Some(0o666));
    assert_eq!(l[0].path, dir.join("system.calld.sock"));
    assert!(l[0].rights.call && !l[1].rights.call);
    assert!(listeners(dir, "system.calld,system.calld", &p).is_err());
    assert!(listeners(dir, "system.calld:x", &p).is_err());
    assert!(listeners(dir, "bad identity", &p).is_err());
    assert!(listeners(dir, "", &p).unwrap().is_empty());
}

#[test]
fn a_watch_of_the_level_is_a_lease_and_an_app_keeps_its_volume() {
    use crate::engine::Holder;
    use ultar_bus::messages::audio::{AppVolume, AudioOutcome};
    let none: crate::engine::Opener = Box::new(|_| Err(std::io::Error::other("no card")));
    let mut s = Sound::new(Engine::new(Vec::new(), none).unwrap());
    let rx = s.rx.take().unwrap();
    let now = Instant::now();
    assert!(!s.watch_level("app.settings", true, now), "no card");
    s.card = true;
    assert!(s.watch_level("app.settings", true, now));
    assert!(matches!(rx.try_recv(), Ok(Cmd::Level(u)) if u == ["app.settings"]));
    s.expire_level(now + apps::LEVEL_LEASE / 2);
    assert!(rx.try_recv().is_err(), "still watched");
    s.expire_level(now + apps::LEVEL_LEASE + Duration::from_secs(1));
    assert!(matches!(rx.try_recv(), Ok(Cmd::Level(u)) if u.is_empty()));
    // the volume of an app
    assert_eq!(s.set_app_volume("browser", 101), AudioOutcome::Invalid);
    assert_eq!(s.set_app_volume("", 10), AudioOutcome::Invalid);
    assert_eq!(s.set_app_volume("browser", 40), AudioOutcome::Done);
    let browser = vec![Holder::App("browser".into())];
    assert!(matches!(rx.try_recv(), Ok(Cmd::AppVolume(h, 400)) if h == browser));
    s.streams.held(browser);
    let want = AppVolume {
        app: "browser".into(),
        percent: 40,
    };
    assert_eq!(s.app_streams(), vec![want]);
    assert_eq!(s.app_volumes(), vec![("browser".to_string(), 40)]);
}

#[test]
fn a_knock_at_a_socket_reaches_the_engine_at_once() {
    let dir = std::env::temp_dir().join(format!("audiod-door-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.sock");
    let _ = std::fs::remove_file(&path);
    let door = UnixListener::bind(&path).unwrap();
    let (tx, rx) = channel();
    let watched = door.try_clone().unwrap();
    std::thread::spawn(move || door_loop(&[watched], &tx));
    // nobody there: nothing is said
    let quiet = rx.recv_timeout(Duration::from_millis(150));
    assert!(matches!(quiet, Err(RecvTimeoutError::Timeout)));
    let app = std::os::unix::net::UnixStream::connect(&path).unwrap();
    assert!(matches!(rx.recv_timeout(IDLE / 2), Ok(Cmd::Knock)));
    door.accept().unwrap();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
