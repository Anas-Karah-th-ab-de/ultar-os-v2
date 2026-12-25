//! The real `ultar-sessiond` with stand-ins for the authentication service, the lock
//! screen, the launcher and the account service. One person at a time
//! (`docs/archiv/architecture/adr-personen.md`): a person is named only once the launcher put their
//! files in place, and leaves only after the launcher ended their apps.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::account_local::{
    ListUsers, LocalUser, LocalUsers, PictureInfo, SetSession, UserKind, UsersReply as AccountReply,
};
use ultar_bus::messages::auth::{UserInfo, Users as AuthUsers, UsersReply as AuthReply};
use ultar_bus::messages::launcher::{
    PersonEnd, PersonEnded, PersonFront, PersonNone, PersonOutcome, PersonReply, PersonWanted,
};
use ultar_bus::messages::lock::{Lock, LockReply};
use ultar_bus::messages::notify::{Post, PostReply};
use ultar_bus::messages::session::{
    SessionOutcome, SessionState, SignOut, SignedIn, SwitchUser, Users,
};
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.sessiond"
register = ["session"]
publish = ["session.state"]
subscribe = ["account.users", "settings.changed", "launcher.person_wanted"]
call = [
    "auth.users", "lock.lock", "account.session", "account.users_list", "settings.get",
    "notify.post", "launcher.person_front", "launcher.person_end", "launcher.person_none",
]

[[rule]]
identity = "system.launcher"
register = ["launcher"]
publish = ["launcher.person_wanted"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.notifyd"
register = ["notify"]

[[rule]]
identity = "system.authd"
register = ["auth"]

[[rule]]
identity = "system.lock"
register = ["lock"]
call = ["session.signed_in", "session.signin", "session.users", "session.system"]

[[rule]]
identity = "system.accountd"
register = ["account"]
publish = ["account.users"]

[[rule]]
identity = "system.shell"
call = ["session.switch_user", "session.sign_out", "session.users", "session.system", "session.signed_in"]
subscribe = ["session.state"]

[[rule]]
identity = "app.notes"
call = ["session.sign_out"]
"#;

const IDS: [&str; 9] = [
    "system.sessiond",
    "system.launcher",
    "system.settingsd",
    "system.notifyd",
    "system.authd",
    "system.lock",
    "system.accountd",
    "system.shell",
    "app.notes",
];

#[derive(Default)]
struct Seen {
    locks: u32,
    lock_ok: bool,
    told: Vec<Option<String>>,
    /// What the settings stand-in answers for `settings.get`.
    settings: std::collections::BTreeMap<String, SettingValue>,
    /// How often `settings.get` was asked (the start read happened).
    queries: u32,
    /// The notifications the session service posted.
    posts: Vec<Post>,
    /// What was asked of the lock screen and the launcher, in order.
    asked: Vec<String>,
    /// What the launcher answers (`None`: done), and how long it takes.
    launcher: Option<PersonOutcome>,
    takes: Duration,
    /// The credential store has no account.
    empty: bool,
}

impl Seen {
    fn take_asked(&mut self) -> Vec<String> {
        std::mem::take(&mut self.asked)
    }
}

fn account(name: &str, uid: u32, kind: UserKind) -> LocalUser {
    LocalUser {
        name: name.into(),
        uid,
        display_name: format!("{name}!"),
        kind,
        picture: PictureInfo::Initials,
        auto_login: false,
        current: false,
        can_sign_in: true,
    }
}

/// badr is the administrator; amal a standard user.
fn accounts(names: &[&str]) -> LocalUsers {
    let all = [
        account("badr", 1000, UserKind::Administrator),
        account("amal", 1002, UserKind::Standard),
    ];
    LocalUsers {
        users: all
            .into_iter()
            .filter(|u| names.contains(&u.name.as_str()))
            .collect(),
        credentials_available: true,
        auto_login_possible: false,
    }
}

/// The launcher stand-in: notes who is put in front and that the person in front leaves.
fn serve_launcher(world: &World, seen: &Arc<Mutex<Seen>>) {
    let s = seen.clone();
    world.serve("system.launcher", "launcher", move |r| {
        let takes = s.lock().unwrap().takes;
        std::thread::sleep(takes);
        let mut s = s.lock().unwrap();
        let _ = match r.method() {
            "person_front" => r.respond::<PersonFront>(|f| {
                let uid = f.uid.unwrap_or(0);
                let owner = f.owner.unwrap_or(0);
                s.asked.push(format!("front {} {uid} {owner}", f.user));
                let outcome = s.launcher.unwrap_or(PersonOutcome::Done);
                Ok(PersonReply { outcome })
            }),
            "person_none" => r.respond::<PersonNone>(|_| {
                s.asked.push("none".into());
                let outcome = PersonOutcome::Done;
                Ok(PersonReply { outcome })
            }),
            _ => r.respond::<PersonEnd>(|_| {
                s.asked.push("end".into());
                Ok(PersonEnded { ended: 2, left: 0 })
            }),
        };
    });
}

fn setup(tag: &str) -> (World, Arc<Mutex<Seen>>) {
    let (world, seen) = setup_without_launcher(tag);
    serve_launcher(&world, &seen);
    (world, seen)
}

fn setup_without_launcher(tag: &str) -> (World, Arc<Mutex<Seen>>) {
    let world = World::new(tag, POLICY, &IDS);
    let seen = Arc::new(Mutex::new(Seen {
        lock_ok: true,
        ..Seen::default()
    }));
    let s = seen.clone();
    world.serve("system.authd", "auth", move |r| {
        let _ = r.respond::<AuthUsers>(|_| {
            let known = if s.lock().unwrap().empty { 0 } else { 2 };
            Ok(AuthReply {
                users: ["amal", "badr"][..known]
                    .iter()
                    .map(|n| UserInfo {
                        name: (*n).into(),
                        display_name: format!("{n}!"),
                        has_pin: false,
                        // badr is the administrator; amal a standard user.
                        admin: *n == "badr",
                    })
                    .collect(),
            })
        });
    });
    serve_settings_notify(&world, &seen);
    let s = seen.clone();
    world.serve("system.lock", "lock", move |r| {
        let _ = r.respond::<Lock>(|_| {
            let mut s = s.lock().unwrap();
            s.locks += 1;
            s.asked.push("lock".into());
            Ok(LockReply { locked: s.lock_ok })
        });
    });
    let s = seen.clone();
    world.serve("system.accountd", "account", move |r| {
        let outcome = || Ok(accounts(&["badr", "amal"]));
        let _ = match r.method() {
            "users_list" => r.respond::<ListUsers>(|_| Ok(AccountReply { outcome: outcome() })),
            _ => r.respond::<SetSession>(|c| {
                s.lock().unwrap().told.push(c.user);
                Ok(AccountReply { outcome: outcome() })
            }),
        };
    });
    (world, seen)
}

/// The settings stand-in (answers `settings.get` from `Seen::settings`) and the
/// notification stand-in (records the posts).
fn serve_settings_notify(world: &World, seen: &Arc<Mutex<Seen>>) {
    let s = seen.clone();
    world.serve("system.settingsd", "settings", move |r| {
        let _ = r.respond::<Get>(|g| {
            let mut s = s.lock().unwrap();
            s.queries += 1;
            Ok(GetReply {
                value: s.settings.get(&g.key).cloned(),
            })
        });
    });
    let s = seen.clone();
    world.serve("system.notifyd", "notify", move |r| {
        let _ = r.respond::<Post>(|p| {
            s.lock().unwrap().posts.push(p);
            Ok(PostReply { id: 1 })
        });
    });
}

fn start(world: &World) -> Daemon {
    let state = world.subdir("state");
    let policy = world.policy_file();
    world.spawn(
        env!("CARGO_BIN_EXE_ultar-sessiond"),
        "system.sessiond",
        &[
            "--policy",
            policy.to_str().unwrap(),
            "--state",
            state.to_str().unwrap(),
        ],
    )
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn outcome<C: Call<Reply = ultar_bus::messages::session::SessionReply>>(
    client: &Client,
    c: &C,
) -> SessionOutcome {
    call(client, c).unwrap().outcome
}

fn signed_in(user: &str) -> SignedIn {
    SignedIn { user: user.into() }
}

fn switch_to(user: &str) -> SwitchUser {
    SwitchUser { user: user.into() }
}

/// The next state that names `user` (or nobody).
fn in_front(state: &ultar_bus::TypedSubscription<SessionState>, user: Option<&str>) {
    let s = state.recv_timeout(WAIT).unwrap();
    assert_eq!(s.user.as_deref(), user);
    assert_eq!(s.signed_in.len(), usize::from(user.is_some()));
}

#[test]
fn sign_in_switch_and_sign_out_with_the_lock_screen() {
    let (world, seen) = setup("flow");
    let mut daemon = start(&world);
    let shell = world.client("system.shell");
    let lock = world.client("system.lock");
    let state = shell.subscribe::<SessionState>().unwrap();
    assert_eq!(state.recv_timeout(WAIT).unwrap(), SessionState::default());
    // Only the sign-in screen reports sign-ins, and only of existing accounts.
    assert_eq!(outcome(&shell, &signed_in("amal")), SessionOutcome::Refused);
    assert_eq!(outcome(&lock, &signed_in("ghost")), SessionOutcome::Unknown);
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Done);
    in_front(&state, Some("amal"));
    assert_eq!(seen.lock().unwrap().take_asked(), ["front amal 1002 1000"]);
    // S-1: while amal's session is in front, nobody else gets it; she comes back to it
    assert_eq!(outcome(&lock, &signed_in("badr")), SessionOutcome::Occupied);
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Done);
    assert!(state.try_recv().unwrap().is_none(), "nothing changed");
    assert!(seen.lock().unwrap().take_asked().is_empty());
    // Switching: locked first, then her apps end, then nobody is in front.
    let nobody = outcome(&shell, &switch_to("nobody"));
    assert_eq!(nobody, SessionOutcome::Unknown);
    assert_eq!(outcome(&shell, &switch_to("badr")), SessionOutcome::Done);
    in_front(&state, None);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock", "end"]);
    assert_eq!(outcome(&lock, &signed_in("badr")), SessionOutcome::Done);
    in_front(&state, Some("badr"));
    assert_eq!(seen.lock().unwrap().take_asked(), ["front badr 1000 1000"]);
    let users = call(&shell, &Users {}).unwrap().users;
    let named: Vec<_> = users.iter().map(|u| (u.name.as_str(), u.active)).collect();
    assert_eq!(named, [("badr", true)]);
    assert_eq!(users[0].display_name, "badr!");
    // Signing out needs the lock screen; without it nothing changes.
    seen.lock().unwrap().lock_ok = false;
    assert_eq!(outcome(&shell, &SignOut {}), SessionOutcome::Unavailable);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock"], "no app ended");
    assert!(state.try_recv().unwrap().is_none());
    seen.lock().unwrap().lock_ok = true;
    assert_eq!(outcome(&shell, &SignOut {}), SessionOutcome::Done);
    in_front(&state, None);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock", "end"]);
    assert_eq!(outcome(&shell, &SignOut {}), SessionOutcome::Invalid);
    // nobody in front, no name: the sign-in screen just comes
    assert_eq!(outcome(&shell, &switch_to("")), SessionOutcome::Done);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock"]);
    assert!(wait_until(WAIT, || seen.lock().unwrap().told.last() == Some(&None)));
    assert_eq!(daemon.terminate(), Some(0));
}

#[test]
fn nobody_is_named_before_their_files_are_in_place() {
    let (world, seen) = setup("order");
    let mut daemon = start(&world);
    let lock = world.client("system.lock");
    let shell = world.client("system.shell");
    let state = shell.subscribe::<SessionState>().unwrap();
    in_front(&state, None);
    // the launcher cannot: nobody is signed in, and the reason is told
    for (answer, told) in [
        (PersonOutcome::Failed, SessionOutcome::Files),
        (PersonOutcome::AppsRun, SessionOutcome::Files),
        (PersonOutcome::Unknown, SessionOutcome::Unavailable),
    ] {
        seen.lock().unwrap().launcher = Some(answer);
        assert_eq!(outcome(&lock, &signed_in("amal")), told, "{answer:?}");
    }
    assert!(state.try_recv().unwrap().is_none());
    assert!(call(&shell, &Users {}).unwrap().users.is_empty());
    // it takes a while: meanwhile the state names nobody
    {
        let mut seen = seen.lock().unwrap();
        (seen.launcher, seen.takes) = (None, Duration::from_millis(900));
    }
    let began = std::time::Instant::now();
    let sign_in = std::thread::spawn(move || outcome(&lock, &signed_in("amal")));
    let named = state.recv_timeout(WAIT).unwrap();
    assert_eq!(named.user.as_deref(), Some("amal"));
    assert!(began.elapsed() >= Duration::from_millis(900), "too early");
    assert_eq!(sign_in.join().unwrap(), SessionOutcome::Done);
    assert_eq!(daemon.terminate(), Some(0));
}

#[test]
fn whoever_signs_in_while_apps_still_save_waits_for_their_end() {
    let (world, seen) = setup("wait");
    let mut daemon = start(&world);
    let lock = world.client("system.lock");
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Done);
    seen.lock().unwrap().take_asked();
    seen.lock().unwrap().takes = Duration::from_millis(700);
    let shell = world.client("system.shell");
    let leaves = std::thread::spawn(move || outcome(&shell, &SignOut {}));
    assert!(wait_until(WAIT, || seen.lock().unwrap().asked == ["lock"]));
    // her apps still save: badr is neither refused nor let in beside them
    assert_eq!(outcome(&lock, &signed_in("badr")), SessionOutcome::Done);
    assert_eq!(leaves.join().unwrap(), SessionOutcome::Done);
    let asked = seen.lock().unwrap().take_asked();
    assert_eq!(asked, ["lock", "end", "front badr 1000 1000"]);
    assert_eq!(daemon.terminate(), Some(0));
}

#[test]
fn the_launcher_hears_again_who_is_in_front() {
    let (world, seen) = setup_without_launcher("again");
    let mut daemon = start(&world);
    let lock = world.client("system.lock");
    // the launcher starts after the sign-in began: waited for, not refused
    let late = std::thread::spawn(move || (outcome(&lock, &signed_in("amal")), lock));
    std::thread::sleep(Duration::from_millis(800));
    serve_launcher(&world, &seen);
    let (told, lock) = late.join().unwrap();
    assert_eq!(told, SessionOutcome::Done);
    assert_eq!(seen.lock().unwrap().take_asked(), ["front amal 1002 1000"]);
    // it ended and came back: it asks, and hears of the person in front
    let launcher = world.client("system.launcher");
    launcher.publish(&PersonWanted {}).unwrap();
    assert!(wait_until(WAIT, || !seen.lock().unwrap().asked.is_empty()));
    assert_eq!(seen.lock().unwrap().take_asked(), ["front amal 1002 1000"]);
    // counter-check: nobody in front, nobody is named
    let shell = world.client("system.shell");
    assert_eq!(outcome(&shell, &SignOut {}), SessionOutcome::Done);
    seen.lock().unwrap().take_asked();
    launcher.publish(&PersonWanted {}).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(seen.lock().unwrap().take_asked().is_empty());
    drop(lock);
    assert_eq!(daemon.terminate(), Some(0));
}

/// Apps belong to somebody's session: while nobody is signed in the launcher starts none. Only a
/// device without any account – where nobody could sign in – lets it start them all the same.
#[test]
fn only_a_device_without_any_account_starts_apps_without_a_person() {
    let (world, seen) = setup("none");
    let mut daemon = start(&world);
    let asked = |wait: u64| {
        std::thread::sleep(Duration::from_millis(wait));
        seen.lock().unwrap().take_asked()
    };
    // nobody signed in, the accounts are said, or only the credential store has one
    let accountd = world.client("system.accountd");
    accountd.publish(&accounts(&["badr", "amal"])).unwrap();
    assert_eq!(asked(700), [""; 0]);
    accountd.publish(&accounts(&[])).unwrap();
    assert_eq!(asked(700), [""; 0]);
    // no store has any
    seen.lock().unwrap().empty = true;
    let mut nobody = accounts(&[]);
    nobody.auto_login_possible = true;
    accountd.publish(&nobody).unwrap();
    assert!(wait_until(WAIT, || !seen.lock().unwrap().asked.is_empty()));
    assert_eq!(asked(300), ["none"]);
    // the launcher started again
    world
        .client("system.launcher")
        .publish(&PersonWanted {})
        .unwrap();
    assert!(wait_until(WAIT, || !seen.lock().unwrap().asked.is_empty()));
    assert_eq!(asked(300), ["none"]);
    // the first account is made: from the next start on somebody has to sign in, also when only
    // the account service knows of it yet (an answer on the same connection: that was taken in)
    accountd.publish(&accounts(&["badr"])).unwrap();
    let _ = accountd.call(&Users {}, Duration::from_secs(5));
    world
        .client("system.launcher")
        .publish(&PersonWanted {})
        .unwrap();
    assert_eq!(asked(700), [""; 0]);
    assert_eq!(daemon.terminate(), Some(0));
}

#[test]
fn apps_are_refused_and_sessions_survive_a_crash_but_not_removed_accounts() {
    let (world, seen) = setup("crash");
    let mut daemon = start(&world);
    let app = world.client("app.notes");
    assert_eq!(outcome(&app, &SignOut {}), SessionOutcome::Refused);
    assert!(matches!(
        app.call(&Users {}, Duration::from_secs(5)),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    let lock = world.client("system.lock");
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Done);
    daemon.crash();
    seen.lock().unwrap().take_asked();
    let mut again = start(&world);
    let shell = world.client("system.shell");
    let state = shell.subscribe::<SessionState>().unwrap();
    in_front(&state, Some("amal"));
    // the launcher is told again (it may have ended too)
    assert!(wait_until(WAIT, || seen.lock().unwrap().asked
        == ["front amal 1002 1000"]));
    seen.lock().unwrap().take_asked();
    // the account service has not read its list yet: that removes nobody
    let accounts_service = world.client("system.accountd");
    accounts_service.publish(&accounts(&[])).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    // (the broker may hold the state of the ended daemon beside that of the new one)
    while let Some(state) = state.try_recv().unwrap() {
        assert_eq!(state.user.as_deref(), Some("amal"));
    }
    assert!(seen.lock().unwrap().take_asked().is_empty());
    // An administrator removed amal: her session ends like a sign-out.
    accounts_service.publish(&accounts(&["badr"])).unwrap();
    in_front(&state, None);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock", "end"]);
    assert_eq!(again.terminate(), Some(0));
    // A damaged state file: nobody is signed in.
    std::fs::write(world.dir.join("state/sessions"), b"ULTARSTATE1\ngarbage").unwrap();
    let mut third = start(&world);
    assert!(call(&shell, &Users {}).unwrap().users.is_empty());
    assert_eq!(third.terminate(), Some(0));
}

/// Minutes since midnight of the wall clock (the service's basis).
fn now_min() -> u16 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    u16::try_from((secs % 86_400) / 60).unwrap()
}

fn hhmm(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The settings service tells sessiond a new value (and answers the next read with it).
fn tell(world: &World, seen: &Arc<Mutex<Seen>>, key: &str, value: SettingValue) {
    seen.lock()
        .unwrap()
        .settings
        .insert(key.into(), value.clone());
    world
        .client("system.settingsd")
        .publish(&Changed {
            key: key.into(),
            value,
        })
        .unwrap();
}

/// One warning for `name`, with the name in its body.
fn assert_warned(seen: &Arc<Mutex<Seen>>, name: &str) {
    let s = seen.lock().unwrap();
    assert_eq!(s.posts.len(), 1, "one warning, not one per tick");
    let body = match &s.posts[0].body {
        ultar_bus::messages::notify::Body::Localized(t) => t,
        other => panic!("warning body: {other:?}"),
    };
    assert!(body
        .args
        .iter()
        .any(|a| matches!(a, ultar_bus::TextArg::Verbatim(v) if v == name)));
}

/// users.parental: a standard user signs in only in the window; an open session is
/// warned shortly before the window ends and signed out at its end (the screen locks
/// first); an administrator is never restricted.
#[test]
fn parental_window_warns_and_ends_standard_sessions() {
    let (world, seen) = setup("parental");
    let mut daemon = start(&world);
    let lock = world.client("system.lock");
    let shell = world.client("system.shell");
    let state = shell.subscribe::<SessionState>().unwrap();
    assert_eq!(state.recv_timeout(WAIT).unwrap(), SessionState::default());
    assert!(wait_until(WAIT, || seen.lock().unwrap().queries >= 3));
    // amal (standard) is in front.
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Done);
    in_front(&state, Some("amal"));
    seen.lock().unwrap().take_asked();
    // A window that began an hour ago and ends in three minutes: the warning is due.
    let m = now_min();
    let from = SettingValue::Text(hhmm((m + 1440 - 60) % 1440));
    let until = SettingValue::Text(hhmm((m + 3) % 1440));
    tell(&world, &seen, "users.parental.from", from);
    tell(&world, &seen, "users.parental.until", until);
    tell(&world, &seen, "users.parental", SettingValue::Flag(true));
    assert!(wait_until(WAIT, || seen
        .lock()
        .unwrap()
        .posts
        .iter()
        .any(|p| p.title.key == "sessiond.parental.title")));
    assert_warned(&seen, "amal");
    // The warning alone changes no session.
    assert!(state.try_recv().ok().flatten().is_none());
    // The window ends now: amal's session ends like a sign-out – locked first, then her apps.
    let end = SettingValue::Text(hhmm(now_min()));
    tell(&world, &seen, "users.parental.until", end);
    in_front(&state, None);
    assert_eq!(seen.lock().unwrap().take_asked(), ["lock", "end"]);
    // Outside the window a standard user cannot sign in; an administrator can.
    assert_eq!(outcome(&lock, &signed_in("amal")), SessionOutcome::Refused);
    assert_eq!(outcome(&lock, &signed_in("badr")), SessionOutcome::Done);
    in_front(&state, Some("badr"));
    std::thread::sleep(Duration::from_millis(400));
    let asked = seen.lock().unwrap().take_asked();
    assert_eq!(asked, ["front badr 1000 1000"], "never ended");
    assert_eq!(daemon.terminate(), Some(0));
}
