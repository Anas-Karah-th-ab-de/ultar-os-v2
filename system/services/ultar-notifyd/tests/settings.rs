//! The real `ultar-notifyd` beside stand-ins for the settings and the sound service: the
//! person's settings about notifications decide what is posted, how it is shown and what is
//! heard, read at the start, followed while it runs, and read again for another person.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::notify::{Body, Category, List, Post, Posted, Urgency};
use ultar_bus::messages::notify_show::{LockShow, Show};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{
    Changed, Get, GetReply, ItemInfo, ItemKind, ListReply, ListRequest, PanelInfo, PersonValues,
    RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::messages::voice::{AudioDone, Play};
use ultar_bus::{Call, Client, Text, TypedSubscription};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.notifyd"
register = ["notify"]
publish = ["notify.posted", "notify.dismissed", "notify.invoked"]
subscribe = ["mesh.note", "session.state", "lock.state", "settings.changed", "settings.person",
             "account.removed"]
call = ["mesh.note_mirror", "settings.list", "settings.get", "audio.play"]

[[rule]]
identity = "system.stand"
register = ["settings", "audio"]
publish = ["settings.changed", "settings.person", "session.state"]

[[rule]]
identity = "system.shell"
call = ["notify.list", "notify.system"]
subscribe = ["notify.posted"]

[[rule]]
identity = "app.*"
call = ["notify.post"]
"#;

type Values = Arc<Mutex<Vec<(String, SettingValue)>>>;

struct Stand {
    client: Client,
    values: Values,
    played: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

fn item((key, value): &(String, SettingValue)) -> ItemInfo {
    ItemInfo {
        key: key.clone(),
        label: Text::key("x"),
        description: Text::key("x"),
        kind: ItemKind::Toggle,
        value: value.clone(),
        default: value.clone(),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::User,
        writable: true,
        pending: false,
        template: false,
    }
}

impl Stand {
    fn new(client: Client, first: &[(&str, SettingValue)]) -> Stand {
        let owned = first.iter().map(|(k, v)| ((*k).to_owned(), v.clone()));
        let stand = Stand {
            values: Arc::new(Mutex::new(owned.collect())),
            played: Arc::default(),
            stop: Arc::default(),
            client,
        };
        let settings = stand.client.register("settings").unwrap();
        let audio = stand.client.register("audio").unwrap();
        let (values, stop) = (stand.values.clone(), stand.stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let Ok(request) = settings.recv_timeout(Duration::from_millis(20)) else {
                    continue;
                };
                if request.method() == Get::METHOD {
                    let _ = request.respond::<Get>(|_| Ok(GetReply { value: None }));
                    continue;
                }
                let _ = request.respond::<ListRequest>(|r| {
                    assert_eq!(r.panel.as_deref(), Some("notifications"));
                    let panel = PanelInfo {
                        id: "notifications".into(),
                        title: Text::key("x"),
                        items: values.lock().unwrap().iter().map(item).collect(),
                    };
                    Ok(ListReply {
                        panels: vec![panel],
                    })
                });
            }
        });
        let (played, stop) = (stand.played.clone(), stand.stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let Ok(request) = audio.recv_timeout(Duration::from_millis(20)) else {
                    continue;
                };
                let _ = request.respond::<Play>(|p| {
                    let heard = p.rate == 48_000 && p.samples.len() > 4800;
                    played.fetch_add(usize::from(heard), Ordering::SeqCst);
                    Ok(AudioDone { ok: true })
                });
            }
        });
        stand
    }

    fn change(&self, key: &str, value: SettingValue) {
        let key = key.to_owned();
        self.client.publish(&Changed { key, value }).unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }

    fn played(&self) -> usize {
        self.played.load(Ordering::SeqCst)
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn note(app: &str) -> Post {
    Post {
        urgency: Urgency::Normal,
        category: Category::Message,
        app_id: app.into(),
        title: Text::key("chat.new_message"),
        body: Body::Verbatim("text".into()),
        actions: Vec::new(),
    }
}

/// Posts for `app` and gives what the shell was told of it (`None`: nothing).
fn shown(app: &Client, name: &str, posted: &TypedSubscription<Posted>) -> Option<Show> {
    let mut id = 0;
    assert!(wait_until(WAIT, || {
        let reply = app.call(&note(name), Duration::from_secs(5));
        id = reply.as_ref().map_or(0, |r| r.id);
        reply.is_ok()
    }));
    let told = posted.recv_timeout(Duration::from_millis(400)).ok();
    told.inspect(|p| assert_eq!(p.id, id)).map(|p| p.show)
}

#[test]
fn the_persons_settings_decide_what_is_shown_and_heard() {
    use SettingValue::Flag;
    let names = [
        "system.notifyd",
        "system.stand",
        "system.shell",
        "app.chat",
        "app.mail",
    ];
    let world = World::new("notify-settings", POLICY, &names);
    let quiet = [
        ("notifications.app.mail.enabled", Flag(false)),
        ("notifications.app.chat.banner", Flag(false)),
    ];
    let stand = Stand::new(world.client("system.stand"), &quiet);
    let policy = world.policy_file();
    let mut daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-notifyd"),
        "system.notifyd",
        &["--policy", policy.to_str().unwrap()],
    );
    let shell = world.client("system.shell");
    let posted = shell.subscribe::<Posted>().unwrap();
    let (chat, mail) = (world.client("app.chat"), world.client("app.mail"));
    // read at the start: chat without a banner, but heard; mail not at all, whatever it says
    let silent = |b, lock| Some(Show { banner: b, lock });
    assert!(wait_until(WAIT, || {
        shown(&chat, "x", &posted) == silent(false, LockShow::App)
    }));
    assert!(wait_until(WAIT, || stand.played() > 0));
    assert_eq!(shown(&mail, "org.ultar.phone", &posted), None);
    let listed = shell.call(&List {}, WAIT).unwrap().notes;
    assert!(listed.iter().all(|n| n.sender == "app.chat"));
    // followed: a banner again, its text on the lock screen, and a burst is heard once
    stand.change("notifications.app.chat.banner", Flag(true));
    stand.change("notifications.lock_screen.show_content", Flag(true));
    std::thread::sleep(Duration::from_millis(3100));
    let before = stand.played();
    for _ in 0..3 {
        assert_eq!(shown(&chat, "x", &posted), silent(true, LockShow::Text));
    }
    assert!(wait_until(WAIT, || stand.played() == before + 1));
    stand.change("notifications.do_not_disturb", Flag(true));
    assert_eq!(shown(&chat, "x", &posted), silent(false, LockShow::Text));
    another_person(&stand, &mail, &posted);
    assert_eq!(daemon.terminate(), Some(0));
}

/// Somebody else is in front: their settings hold, not the ones of before – also when the
/// settings service still gave the old ones right after the change.
fn another_person(stand: &Stand, mail: &Client, posted: &TypedSubscription<Posted>) {
    let user = Some("layla".to_owned());
    let state = SessionState {
        user: user.clone(),
        ..SessionState::default()
    };
    stand.client.publish(&state).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        shown(mail, "x", posted),
        None,
        "the values of before were read"
    );
    stand.values.lock().unwrap().clear();
    stand.client.publish(&PersonValues { user }).unwrap();
    let theirs = Show {
        banner: true,
        lock: LockShow::App,
    };
    assert!(wait_until(WAIT, || shown(mail, "x", posted) == Some(theirs)));
}
