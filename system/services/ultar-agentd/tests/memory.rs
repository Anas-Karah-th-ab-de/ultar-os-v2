//! The real `ultar-agentd` keeping notes and tasks: a note is a private file in the
//! helper's folder, removing one is confirmed by the person, and while incognito nothing
//! is kept, nothing kept is read, and no model gets a word of it.

mod log_sink;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{
    Activity, Answer, Ask, Card, Memory, MemoryEdit, MemoryEdited, MemoryForget, MemoryKind,
    StepOutcome, ACT_KEY, INCOGNITO_KEY,
};
use ultar_agentd::service::ZONE_KEY;
use ultar_bus::messages::llm::{Completion, LlmState, ModelClass};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::settings::{
    Changed, Get, GetReply, PersonValues, Set, SetReply, SettingValue,
};
use ultar_bus::messages::sysdialog::AuthResult;
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card"]
subscribe = ["session.state", "settings.person", "account.removed", "llm.state", "mesh.state",
             "llmcloud.state", "settings.changed", "lock.state",
             "notify.posted", "volumes.state", "folders.added"]
call = ["llm.complete", "llm.complete_stream", "settings.get", "settings.set", "sysdialog.authenticate", "sysdialog.consent"]

[[rule]]
identity = "system.stand_in"
register = ["llm", "settings", "sysdialog"]
publish = ["llm.state", "settings.changed", "settings.person"]

[[rule]]
identity = "system.shell"
call = ["agent.ask"]
subscribe = ["agent.card"]

[[rule]]
identity = "system.lock"
publish = ["lock.state"]

[[rule]]
identity = "app.settings"
call = ["agent.memory", "agent.memory_forget", "agent.memory_edit"]
subscribe = ["agent.activity"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

#[derive(Default)]
struct Seen {
    script: Mutex<Vec<&'static str>>,
    /// Every prompt a model was given.
    prompts: Mutex<Vec<String>>,
    confirm: AtomicBool,
    /// The helper switched incognito off for this start (it does that once).
    reset: AtomicBool,
    asked_to_confirm: Mutex<Vec<String>>,
}

struct Bench {
    world: World,
    _daemon: Daemon,
    shell: Client,
    stand_in: Client,
    seen: Arc<Seen>,
    state: PathBuf,
}

fn serve(world: &World, seen: &Arc<Seen>) {
    let s = seen.clone();
    world.serve("system.stand_in", "llm", move |request| {
        if let Ok(ask) = ultar_svckit::testkit::completion_asked(&request) {
            s.prompts.lock().unwrap().push(ask.prompt);
            let mut script = s.script.lock().unwrap();
            let text = if script.is_empty() {
                String::new()
            } else {
                script.remove(0).to_owned()
            };
            let ok = !text.is_empty();
            let _ = request.reply(&Completion {
                ok,
                text,
                ..Completion::default()
            });
        }
    });
    let s = seen.clone();
    world.serve("system.stand_in", "settings", move |request| {
        if let Ok(get) = request.decode::<Get>() {
            // the person switched acting on and lives in Tokyo; nothing else is set
            let value = match &*get.key {
                ACT_KEY => Some(SettingValue::Flag(true)),
                ZONE_KEY => Some(SettingValue::Text("Asia/Tokyo".into())),
                _ => None,
            };
            let _ = request.reply(&GetReply { value });
        } else if let Ok(set) = request.decode::<Set>() {
            s.reset.fetch_or(set.key == INCOGNITO_KEY, Ordering::SeqCst);
            let _ = request.reply(&SetReply { changed: true });
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    });
    let s = seen.clone();
    world.serve("system.stand_in", "sysdialog", move |request| {
        if let Ok(ask) = ultar_svckit::testkit::dialog_asked(&request) {
            let asked = ask.clone();
            s.asked_to_confirm.lock().unwrap().push(ask.action.key);
            let result = if s.confirm.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let _ = request.reply(&ultar_svckit::testkit::dialog_answer(&asked, result));
        }
    });
}

fn bench(tag: &str) -> Bench {
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "system.lock",
        "app.settings",
    ];
    let world = World::new(tag, POLICY, &ids);
    let seen = Arc::new(Seen::default());
    serve(&world, &seen);
    let stand_in = world.client("system.stand_in");
    let ready = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
        loading: false,
    };
    stand_in.publish(&ready).unwrap();
    let state = world.subdir("agent-state");
    let log = log_sink::LogSink::new(&world.dir);
    let args = [
        "--log-socket",
        &log.arg(),
        "--state",
        state.to_str().unwrap(),
    ];
    world.person_in_front(Some("amal"));
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    Bench {
        shell: world.client("system.shell"),
        world,
        _daemon: daemon,
        stand_in,
        seen,
        state: state.join("people/amal"),
    }
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn tool(name: &str, arg: &str, value: &str) -> [&'static str; 2] {
    let line = format!("{{\"tool\":\"{name}\",\"args\":{{\"{arg}\":\"{value}\"}}}}");
    [Box::leak(line.into_boxed_str()), "{\"say\":\"ok\"}"]
}

/// Asks with the model saying `script`, until the first step has the outcome `wanted`
/// (the model, or a setting, may still be on its way). The request never begins with a
/// word the smallest help understands.
fn ask(b: &Bench, script: &[&'static str], wanted: StepOutcome) -> Answer {
    let ask = Ask::new("please, as I said");
    let mut answer = None;
    let reached = wait_until(WAIT, || {
        *b.seen.script.lock().unwrap() = script.to_vec();
        answer = call(&b.shell, &ask).ok();
        let first = answer.as_ref().and_then(|a| a.steps.first());
        first.is_some_and(|s| s.outcome == wanted)
    });
    assert!(reached, "{answer:?}");
    answer.unwrap()
}

fn files(b: &Bench, shelf: &str) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(b.state.join(shelf)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn incognito(b: &Bench, on: bool) {
    let changed = Changed {
        key: INCOGNITO_KEY.into(),
        value: SettingValue::Flag(on),
    };
    b.stand_in.publish(&changed).unwrap();
}

#[test]
fn a_note_is_a_private_file_and_forgetting_it_is_confirmed_by_the_person() {
    let b = bench("agent-memory-notes");
    let kept = ask(
        &b,
        &tool("remember", "text", "the door code is 4711"),
        StepOutcome::Done,
    );
    assert_eq!(kept.steps[0].tool, "remember");
    assert_eq!(files(&b, "memory"), ["1.note"]);
    let file = b.state.join("memory/1.note");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let dir = std::fs::metadata(b.state.join("memory")).unwrap();
    assert_eq!(dir.permissions().mode() & 0o777, 0o700);
    // the model is told the note when it asks for it, as the result of the tool
    ask(&b, &tool("recall", "about", "door"), StepOutcome::Done);
    let told = |b: &Bench| {
        let prompts = b.seen.prompts.lock().unwrap();
        prompts
            .iter()
            .any(|p| p.contains("#1: the door code is 4711"))
    };
    assert!(told(&b));
    // a note that is not there: said at once, the person is not asked
    ask(&b, &tool("forget", "id", "7"), StepOutcome::Failed);
    assert!(b.seen.asked_to_confirm.lock().unwrap().is_empty());
    // forgetting: nothing goes without the person's confirmation
    ask(&b, &tool("forget", "id", "1"), StepOutcome::NotConfirmed);
    assert_eq!(
        *b.seen.asked_to_confirm.lock().unwrap(),
        ["agent.action.forget"]
    );
    assert_eq!(files(&b, "memory"), ["1.note"]);
    b.seen.confirm.store(true, Ordering::SeqCst);
    ask(&b, &tool("forget", "id", "all"), StepOutcome::Done);
    assert!(files(&b, "memory").is_empty());
    // tasks: added, done, deleted after the confirmation
    ask(
        &b,
        &tool("task_add", "text", "call the bank"),
        StepOutcome::Done,
    );
    ask(&b, &tool("task_done", "id", "1"), StepOutcome::Done);
    let text = std::fs::read_to_string(b.state.join("tasks/1.task")).unwrap();
    assert!(
        text.contains("\"done\":true") && text.contains("call the bank"),
        "{text}"
    );
    ask(&b, &tool("task_delete", "id", "1"), StepOutcome::Done);
    assert!(files(&b, "tasks").is_empty());
    assert_eq!(
        b.seen.asked_to_confirm.lock().unwrap().last().unwrap(),
        "agent.action.task_delete"
    );
}

/// A model knows neither the day nor the time ("I have no access to the current time", test
/// device, 26.12.2026): every ask says both, in the time zone of the person.
#[test]
fn every_ask_says_what_time_it_is_for_the_person() {
    let b = bench("agent-memory-clock");
    let look = ["{\"tool\":\"tasks\"}", "{\"say\":\"ok\"}"];
    // (the settings are read once the helper runs)
    assert!(wait_until(WAIT, || {
        b.seen.prompts.lock().unwrap().clear();
        ask(&b, &look, StepOutcome::Done);
        let prompts = b.seen.prompts.lock().unwrap();
        let told = |p: &String| {
            let line = p.lines().find(|l| l.starts_with("(It is now "));
            line.is_some_and(|l| l.ends_with(", time zone Asia/Tokyo (UTC+09:00).)"))
        };
        prompts.len() >= 2 && prompts.iter().all(told)
    }));
    // who asks for nothing else is told without a model
    b.seen.prompts.lock().unwrap().clear();
    let answer = call(&b.shell, &Ask::new("Wie spät ist es?")).unwrap();
    assert_eq!(answer.text.key, "agent.tells.now");
    assert!(b.seen.prompts.lock().unwrap().is_empty());
}

#[test]
fn incognito_keeps_nothing_and_gives_no_model_a_kept_word() {
    let b = bench("agent-memory-incognito");
    ask(
        &b,
        &tool("remember", "text", "the safe opens with 9321"),
        StepOutcome::Done,
    );
    b.seen.prompts.lock().unwrap().clear();
    // the helper switches incognito off once after its start: only then the person's
    // switch stays
    assert!(wait_until(WAIT, || b.seen.reset.load(Ordering::SeqCst)));
    incognito(&b, true);
    // The switch reaches the helper as an event, on its own way: wait with a question that
    // keeps nothing until incognito holds, so no retry below writes before it does.
    ask(
        &b,
        &["{\"tool\":\"tasks\"}", "{\"say\":\"ok\"}"],
        StepOutcome::Failed,
    );
    b.seen.prompts.lock().unwrap().clear();
    // nothing is kept
    ask(
        &b,
        &tool("remember", "text", "a second secret"),
        StepOutcome::Failed,
    );
    ask(
        &b,
        &tool("task_add", "text", "a secret task"),
        StepOutcome::Failed,
    );
    assert_eq!(files(&b, "memory"), ["1.note"]);
    assert!(files(&b, "tasks").is_empty());
    // nothing kept is read: no model is given a word of the note
    ask(&b, &tool("recall", "about", ""), StepOutcome::Failed);
    ask(
        &b,
        &["{\"tool\":\"tasks\"}", "{\"say\":\"ok\"}"],
        StepOutcome::Failed,
    );
    // a word of the note, as a word: the markers around data (P6.7) are 16 random hex
    // digits and hold "9321" now and then (about one run in 1300) without leaking anything
    let leaked = |b: &Bench| {
        let prompts = b.seen.prompts.lock().unwrap();
        prompts.iter().any(|p| {
            p.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| matches!(word, "safe" | "opens" | "9321"))
        })
    };
    assert!(!leaked(&b));
    // and nothing is removed behind the person's back either
    b.seen.confirm.store(true, Ordering::SeqCst);
    ask(&b, &tool("forget", "id", "all"), StepOutcome::Failed);
    assert!(b.seen.asked_to_confirm.lock().unwrap().is_empty());
    assert_eq!(files(&b, "memory"), ["1.note"]);
    // incognito off: the note is there again
    incognito(&b, false);
    ask(&b, &tool("recall", "about", ""), StepOutcome::Done);
    assert!(leaked(&b));
}

/// OFFEN-PLAN 5.3a: Settings reads, changes and removes what the helper keeps, by number; a
/// task added with a due time carries it.
#[test]
fn settings_reads_changes_and_removes_entries() {
    let b = bench("agent-memory-settings");
    let settings = b.world.client("app.settings");
    let script = [
        "{\"tool\":\"task_add\",\"args\":{\"text\":\"call the bank\",\"due\":\"30\"}}",
        "{\"say\":\"ok\"}",
    ];
    ask(&b, &script, StepOutcome::Done);
    let note = tool("remember", "text", "the door code is 4711");
    ask(&b, &note, StepOutcome::Done);
    let list = call(&settings, &Memory {}).unwrap();
    assert!(!list.kept_nowhere);
    assert_eq!(list.notes[0].text, "the door code is 4711");
    let task = &list.tasks[0];
    assert_eq!((task.id, task.text.as_str()), (1, "call the bank"));
    let due = task.due.unwrap();
    assert!(
        (task.at + 30 * 60..=task.at + 31 * 60).contains(&due),
        "{task:?}"
    );
    // the person changes a note and removes it
    let edit = |id: u32, text: &str| MemoryEdit {
        kind: MemoryKind::Note,
        id,
        text: text.into(),
    };
    let done = call(&settings, &edit(1, "the door code is 1234")).unwrap();
    assert_eq!(done, MemoryEdited::Done);
    assert_eq!(
        call(&settings, &edit(9, "x")).unwrap(),
        MemoryEdited::NoEntry
    );
    assert_eq!(
        call(&settings, &edit(1, " ")).unwrap(),
        MemoryEdited::BadText
    );
    let note = std::fs::read_to_string(b.state.join("memory/1.note")).unwrap();
    assert!(note.contains("1234") && !note.contains("4711"), "{note}");
    let forget = |kind, id| MemoryForget { kind, id };
    let one = forget(MemoryKind::Note, Some(1));
    assert_eq!(call(&settings, &one).unwrap().removed, 1);
    assert_eq!(call(&settings, &one).unwrap().removed, 0);
    assert!(files(&b, "memory").is_empty());
    let all = forget(MemoryKind::Task, None);
    assert_eq!(call(&settings, &all).unwrap().removed, 1);
    assert!(files(&b, "tasks").is_empty());
}

/// OFFEN-PLAN 5.3a: a task whose time has come shows once as a reminder card – not while the
/// session is locked; one not yet due shows nothing.
#[test]
fn a_due_task_shows_as_a_card_once_and_not_while_locked() {
    let b = bench("agent-memory-reminder");
    std::fs::create_dir_all(b.state.join("tasks")).unwrap();
    let past = "{\"at\":1,\"text\":\"water the plants\",\"done\":false,\"due\":2}";
    std::fs::write(b.state.join("tasks/2.task"), past).unwrap();
    let later = "{\"at\":1,\"text\":\"later\",\"done\":false,\"due\":99999999999}";
    std::fs::write(b.state.join("tasks/3.task"), later).unwrap();
    let cards = b.shell.subscribe::<Card>().unwrap();
    let lock = b.world.client("system.lock");
    let reminders = |wait: Duration| {
        let mut seen = Vec::new();
        let end = std::time::Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
            if let Ok(card) = cards.recv_timeout(left) {
                if card.text.key == "agent.reminder" {
                    seen.push(card.text.args.clone());
                }
            }
        }
        seen
    };
    // locked: no card (the helper ticks every 5 s)
    lock.publish(&LockStatus { locked: true }).unwrap();
    assert!(reminders(Duration::from_secs(7)).is_empty());
    let shown = std::fs::read_to_string(b.state.join("tasks/2.task")).unwrap();
    assert!(!shown.contains("\"reminded\":true"), "{shown}");
    // open: the card, once
    lock.publish(&LockStatus { locked: false }).unwrap();
    let seen = reminders(Duration::from_secs(12));
    let words = ultar_bus::TextArg::Verbatim("water the plants".into());
    assert_eq!(seen, [[words]]);
}

/// OFFEN-PLAN 5.3a: notes, tasks and the list of what was done belong to the person in front.
/// Another person sees none of them, nobody at the sign-in screen does, and what the first one
/// had running is stopped.
#[test]
fn each_person_has_notes_and_a_list_of_their_own() {
    let b = bench("agent-memory-people");
    let settings = b.world.client("app.settings");
    let mine = "the door code is 4711";
    ask(&b, &tool("remember", "text", mine), StepOutcome::Done);
    let notes = |wanted: usize| {
        wait_until(WAIT, || {
            call(&settings, &Memory {}).is_ok_and(|m| m.notes.len() == wanted && !m.kept_nowhere)
        })
    };
    let log = settings.subscribe::<Activity>().unwrap();
    let mut last = Activity::default();
    let mut listed = |holds: bool| {
        wait_until(WAIT, || {
            while let Ok(Some(now)) = log.try_recv() {
                last = now;
            }
            holds != last.entries.is_empty()
        })
    };
    assert!(notes(1) && listed(true));
    // the next person: nothing of it, neither on the page nor for a model
    b.world.person_in_front(Some("omar"));
    assert!(notes(0) && listed(false));
    b.seen.prompts.lock().unwrap().clear();
    ask(&b, &tool("recall", "about", ""), StepOutcome::Done);
    ask(
        &b,
        &tool("remember", "text", "omars note"),
        StepOutcome::Done,
    );
    let told = |words: &str| {
        let prompts = b.seen.prompts.lock().unwrap();
        prompts.iter().any(|p| p.contains(words))
    };
    assert!(!told("4711"));
    let other = b.state.with_file_name("omar");
    assert!(other.join("memory/1.note").exists());
    // nobody in front: nothing is kept or shown
    b.world.person_in_front(None);
    assert!(wait_until(WAIT, || {
        call(&settings, &Memory {}).is_ok_and(|m| m.kept_nowhere && m.notes.is_empty())
    }));
    assert!(listed(false));
    // back again: the first person's own
    b.world.person_in_front(Some("amal"));
    assert!(notes(1) && listed(true));
    ask(&b, &tool("recall", "about", ""), StepOutcome::Done);
    assert!(told("4711"));
}

/// OFFEN-PLAN 1.6: what the person before allowed counts for nobody else. The settings service
/// still answers with their values when the next person comes in front; the helper takes what it
/// says only when it says whose it is (`settings.person`).
#[test]
fn what_the_person_before_allowed_is_not_allowed_by_the_next_one() {
    let b = bench("agent-person-values");
    let theirs = |user: &str| {
        let user = Some(user.to_owned());
        b.stand_in.publish(&PersonValues { user }).unwrap();
    };
    theirs("amal");
    let note = tool("remember", "text", "a note");
    ask(&b, &note, StepOutcome::Done);
    b.world.person_in_front(Some("omar"));
    let settings = b.world.client("app.settings");
    assert!(wait_until(WAIT, || {
        call(&settings, &Memory {}).is_ok_and(|m| m.notes.is_empty() && !m.kept_nowhere)
    }));
    // the settings are still amal's: neither asked for nor told are they taken for omar's
    let changed = Changed {
        key: ACT_KEY.into(),
        value: SettingValue::Flag(true),
    };
    b.stand_in.publish(&changed).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(7);
    while std::time::Instant::now() < until {
        ask(&b, &note, StepOutcome::NotAllowed);
        std::thread::sleep(Duration::from_millis(200));
    }
    theirs("omar");
    ask(&b, &note, StepOutcome::Done);
}
