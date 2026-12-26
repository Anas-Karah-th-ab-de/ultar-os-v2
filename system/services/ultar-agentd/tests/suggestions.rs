//! The real `ultar-agentd` proposing something by itself (OFFEN-PLAN 5.3b) on a broker with the
//! shipped rules: only after the person switched it on, from counters of its own, one card; "Do
//! it" opens the app without a further question, "Not now" lets it rest; nothing while the
//! session is locked or the person is incognito; switching it off deletes the counters.

mod log_sink;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent::{AgentState, Ask, StepOutcome, ACT_KEY, INCOGNITO_KEY};
use ultar_bus::messages::agent_suggest::{Suggestion, SuggestionAnswer, SUGGEST_KEY};
use ultar_bus::messages::launcher::{InstanceState, List, ListReply, Start, StartReply};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::settings::{Changed, Get, GetReply, Set, SetReply, SettingValue};
use ultar_bus::{Call, Client, ErrorCode, TextArg, TypedSubscription};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
const DAY: u64 = 86_400;
/// The helper looks every five seconds.
const LOOKS: Duration = Duration::from_secs(12);

struct Bench {
    world: World,
    _daemon: Daemon,
    _log: log_sink::LogSink,
    shell: Client,
    settings: Client,
    cards: TypedSubscription<Suggestion>,
    /// The apps that were started.
    started: Arc<Mutex<Vec<String>>>,
    counters: PathBuf,
}

/// Three days ago, the day before yesterday and yesterday, at this time: `app` was opened.
fn habit(app: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let times: Vec<u64> = (1..=3).rev().map(|d| now.as_secs() - d * DAY).collect();
    format!(r#"[{{"tool":"open_app","value":"{app}","times":{times:?}}}]"#)
}

/// The settings service: the helper may act, and suggest where `on`.
fn serve_settings(world: &World, on: bool) {
    world.serve("system.settingsd", "settings", move |request| {
        if let Ok(get) = request.decode::<Get>() {
            let set = get.key == ACT_KEY || (on && get.key == SUGGEST_KEY);
            let value = set.then_some(SettingValue::Flag(true));
            let _ = request.reply(&GetReply { value });
        } else if request.decode::<Set>().is_ok() {
            let _ = request.reply(&SetReply { changed: true });
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    });
}

fn bench(tag: &str, on: bool, counters: Option<&str>) -> Bench {
    let who = [
        "system.agentd",
        "system.launcher",
        "system.settingsd",
        "system.shell",
        "system.lock",
    ];
    let world = World::new(tag, SHIPPED, &who);
    let started = Arc::new(Mutex::new(Vec::new()));
    let seen = started.clone();
    world.serve("system.launcher", "launcher", move |request| {
        if request.decode::<List>().is_ok() {
            let _ = request.reply(&ListReply { apps: Vec::new() });
        } else if let Ok(start) = request.decode::<Start>() {
            seen.lock().unwrap().push(start.app);
            let _ = request.reply(&StartReply {
                state: InstanceState::Running,
                pid: 1,
                already: false,
                opened: false,
            });
        }
    });
    serve_settings(&world, on);
    let state = world.subdir("agent-state");
    let home = state.join("people/amal");
    std::fs::create_dir_all(&home).unwrap();
    if let Some(counters) = counters {
        std::fs::write(home.join("habits.json"), counters).unwrap();
    }
    let log = log_sink::LogSink::new(&world.dir);
    let args = [
        "--log-socket",
        &log.arg(),
        "--state",
        state.to_str().unwrap(),
    ];
    world.person_in_front(Some("amal"));
    let shell = world.client("system.shell");
    let ready = shell.subscribe::<AgentState>().unwrap();
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    ready.recv_timeout(WAIT).expect("the helper runs");
    Bench {
        cards: shell.subscribe().unwrap(),
        shell,
        settings: world.client("system.settingsd"),
        started,
        counters: home.join("habits.json"),
        _daemon: daemon,
        _log: log,
        world,
    }
}

impl Bench {
    fn lock(&self, locked: bool) {
        let lock = self.world.client("system.lock");
        lock.publish(&LockStatus { locked }).unwrap();
    }

    fn set(&self, key: &str, on: bool) {
        let value = SettingValue::Flag(on);
        let key = key.to_owned();
        self.settings.publish(&Changed { key, value }).unwrap();
    }

    /// The next card, if one comes.
    fn card(&self) -> Option<Suggestion> {
        self.cards.recv_timeout(LOOKS).ok()
    }

    /// Asked again while the helper is not on the bus yet.
    fn call<C: Call>(&self, c: &C) -> C::Reply {
        let mut last = None;
        wait_until(WAIT, || {
            last = self.shell.call(c, Duration::from_secs(30)).ok();
            last.is_some()
        });
        last.unwrap()
    }
}

#[test]
fn do_it_opens_the_app_and_nothing_more_is_asked() {
    let b = bench("suggest-yes", true, Some(&habit("files")));
    assert_eq!(
        b.card(),
        None,
        "the lock screen has not said that it is open"
    );
    b.lock(false);
    let card = b.card().expect("a card");
    assert_eq!(card.text.key, "agent.suggest.open_app");
    assert_eq!(card.text.args, [TextArg::Verbatim("files".into())]);
    assert!(
        b.started.lock().unwrap().is_empty(),
        "nothing without a yes"
    );
    let answer = |id, yes| b.call(&SuggestionAnswer { id, yes }).taken;
    assert!(!answer(card.id + 1, true), "another number is no answer");
    assert!(answer(card.id, true) && !answer(card.id, true));
    let opened = || *b.started.lock().unwrap() == ["files"];
    assert!(wait_until(WAIT, opened));
    // it counts like a request of the person, and today it is not proposed again
    let four = || {
        let kept = std::fs::read_to_string(&b.counters).unwrap_or_default();
        let kept: serde_json::Value = serde_json::from_str(&kept).unwrap_or_default();
        kept[0]["times"]
            .as_array()
            .is_some_and(|times| times.len() == 4)
    };
    assert!(wait_until(WAIT, four), "it was not counted");
    assert_eq!(b.card(), None);
}

#[test]
fn a_card_is_taken_back_when_the_screen_is_locked_or_the_person_goes_incognito() {
    let b = bench("suggest-back", true, Some(&habit("files")));
    b.lock(false);
    let card = b.card().expect("a card");
    b.lock(true);
    assert_eq!(b.card().map(|c| c.id), Some(0));
    assert!(
        !b.call(&SuggestionAnswer {
            id: card.id,
            yes: true
        })
        .taken
    );
    b.set(INCOGNITO_KEY, true);
    b.lock(false);
    assert_eq!(b.card(), None, "incognito: nothing is proposed");
    assert!(b.started.lock().unwrap().is_empty());
}

#[test]
fn it_is_off_until_the_person_wants_it_and_off_again_deletes_the_counters() {
    let b = bench("suggest-off", false, None);
    b.lock(false);
    let open = || b.call(&Ask::new("open files"));
    let done = |s: &ultar_bus::messages::agent::Answer| {
        s.steps
            .first()
            .is_some_and(|s| s.outcome == StepOutcome::Done)
    };
    assert!(wait_until(WAIT, || done(&open())), "the helper may act");
    assert!(!b.counters.exists(), "nothing is counted while it is off");
    b.set(SUGGEST_KEY, true);
    assert!(wait_until(WAIT, || done(&open()) && b.counters.exists()));
    let kept = std::fs::read_to_string(&b.counters).unwrap();
    assert!(
        kept.contains("open_app") && kept.contains("files"),
        "{kept}"
    );
    b.set(SUGGEST_KEY, false);
    assert!(wait_until(WAIT, || !b.counters.exists()));
}

/// Off forgets the pause of an hour between two cards as well: on again, what is a habit by then
/// is proposed at the next look (so the check on the device sees its card twice on one day).
#[test]
fn switched_off_and_on_again_it_starts_anew() {
    let b = bench("suggest-again", true, Some(&habit("files")));
    b.lock(false);
    let first = b.card().expect("a card").id;
    let no = SuggestionAnswer {
        id: first,
        yes: false,
    };
    assert!(b.call(&no).taken);
    b.set(SUGGEST_KEY, false);
    assert!(wait_until(WAIT, || !b.counters.exists()));
    std::fs::write(&b.counters, habit("files")).unwrap();
    b.set(SUGGEST_KEY, true);
    let second = b.card().expect("a second card on the same day").id;
    assert!(second > first);
}

/// Another person comes in front (OFFEN-PLAN 1.6): the card goes, and what the first one often
/// asks for is neither proposed to them nor counted with theirs.
#[test]
fn a_habit_is_its_own_persons() {
    let b = bench("suggest-person", true, Some(&habit("files")));
    b.lock(false);
    let card = b.card().expect("a card");
    b.world.person_in_front(Some("omar"));
    assert_eq!(b.card().map(|c| c.id), Some(0), "taken back");
    assert!(
        !b.call(&SuggestionAnswer {
            id: card.id,
            yes: true
        })
        .taken
    );
    assert_eq!(b.card(), None, "omar never asked for it");
    assert!(b.started.lock().unwrap().is_empty());
    let kept = std::fs::read_to_string(&b.counters).unwrap();
    assert!(kept.contains("files"), "amal's counters are still hers");
    let people = b
        .counters
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap();
    assert!(!people.join("omar/habits.json").exists());
}
