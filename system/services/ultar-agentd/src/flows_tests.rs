use super::*;
use std::cell::RefCell;
use std::path::PathBuf;

struct Fake {
    used: RefCell<Vec<String>>,
    fails: &'static str,
    /// The log service cannot be reached.
    log_down: bool,
    audited: RefCell<Vec<crate::audit::Entry>>,
}

impl Toolbox for Fake {
    fn run(&self, call: &Call) -> Outcome {
        // every step of a flow is data from outside (S-13): a change waits for the person
        assert!(call.tainted, "{} unmarked", call.tool);
        self.used.borrow_mut().push(call.tool.clone());
        if call.tool == self.fails {
            (StepOutcome::Failed, String::new())
        } else {
            (StepOutcome::Done, "ok".to_owned())
        }
    }

    fn audit(&self, entry: &crate::audit::Entry) -> bool {
        self.audited.borrow_mut().push(*entry);
        !(entry.intent && self.log_down)
    }
}

fn fake(fails: &'static str) -> Fake {
    Fake {
        used: RefCell::new(Vec::new()),
        fails,
        log_down: false,
        audited: RefCell::new(Vec::new()),
    }
}

fn flow(steps: &str, when: &str) -> Flow {
    Flow {
        name: "Quiet evening".to_owned(),
        trigger: parse_trigger(when).unwrap(),
        steps: parse_steps(steps).unwrap(),
        consent: None,
        enabled: true,
        shown: Vec::new(),
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-flows-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn triggers_are_read_and_written_the_same_way() {
    for (text, trigger) in [
        ("manual", Trigger::Manual),
        ("every 15m", Trigger::Every(15)),
        ("every 2h", Trigger::Every(120)),
        ("daily 07:30", Trigger::Daily(450)),
    ] {
        assert_eq!(parse_trigger(text), Some(trigger.clone()));
        assert_eq!(trigger_words(&trigger), text);
    }
    for bad in [
        "every 1m",
        "every 0h",
        "daily 24:00",
        "daily 7",
        "hourly",
        "every m",
    ] {
        assert_eq!(parse_trigger(bad), None, "{bad}");
    }
}

#[test]
fn steps_are_read_with_their_arguments() {
    let steps = parse_steps(
        "set_volume percent=20; mute on=true ; ask_device device=tab request=open the door",
    )
    .unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].args["percent"], "20");
    assert_eq!(steps[2].args["request"], "open the door");
    assert_eq!(parse_steps("mute true"), None);
    // the same steps as a JSON list, as a model may write them
    let listed = parse_steps(r#"["set_volume percent=20; mute on=true", "lock"]"#).unwrap();
    let tools: Vec<&str> = listed.iter().map(|s| s.tool.as_str()).collect();
    assert_eq!(tools, ["set_volume", "mute", "lock"]);
}

#[test]
fn a_flow_uses_only_the_helpers_tools_with_their_arguments() {
    assert_eq!(fault(&flow("set_volume percent=20; lock", "manual")), None);
    assert!(fault(&flow("format_disk", "manual"))
        .unwrap()
        .contains("no such tool"));
    assert!(fault(&flow("set_volume", "manual"))
        .unwrap()
        .contains("needs the argument"));
    assert!(fault(&flow("lock now=yes", "manual"))
        .unwrap()
        .contains("no argument"));
    assert!(fault(&flow("flow_run name=x", "manual"))
        .unwrap()
        .contains("cannot use"));
    let many = vec!["lock"; MAX_STEPS + 1].join("; ");
    assert!(fault(&flow(&many, "manual")).is_some());
    // a model that wrote something else sees how steps are written, and the example is right
    let steps = parse_steps(r#"["tool","open_app","app","files"]"#).unwrap();
    let odd = Flow {
        steps,
        ..flow("lock", "manual")
    };
    assert!(fault(&odd).unwrap().ends_with(STEPS_FORM));
    let example = STEPS_FORM.rsplit("like: ").next().unwrap();
    assert_eq!(fault(&flow(example, "manual")), None);
}

#[test]
fn a_run_ends_at_the_first_step_that_fails() {
    let (f, tools) = (
        flow("set_volume percent=20; mute on=true; lock", "manual"),
        fake("mute"),
    );
    let report = run(&f, &tools, &Limits::default());
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(*tools.used.borrow(), ["set_volume", "mute"]);
    let all = run(&f, &fake(""), &Limits::default());
    assert_eq!((all.done, all.ok), (3, true));
}

#[test]
fn a_run_never_uses_what_the_person_closed() {
    let (f, tools) = (flow("battery; set_volume percent=20", "manual"), fake(""));
    let limits = Limits {
        read_only: true,
        ..Limits::default()
    };
    let report = run(&f, &tools, &limits);
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(*tools.used.borrow(), ["battery"]);
    assert!(report.told.contains("only look"));
}

/// P6.8: every step of a flow is in the audit log; without the log service a flow looks but
/// changes nothing.
#[test]
fn a_flow_changes_nothing_while_the_audit_log_cannot_be_written() {
    let f = flow("battery; set_volume percent=20; lock", "manual");
    let tools = fake("");
    let all = run(&f, &tools, &Limits::default());
    assert_eq!((all.done, all.ok), (3, true));
    let kinds: Vec<(bool, &str)> = tools
        .audited
        .borrow()
        .iter()
        .map(|e| (e.intent, e.tool.map_or("", |t| t.name)))
        .collect();
    assert_eq!(
        kinds,
        [
            (false, "battery"),
            (true, "set_volume"),
            (false, "set_volume"),
            (true, "lock"),
            (false, "lock")
        ]
    );
    let down = Fake {
        log_down: true,
        ..fake("")
    };
    let report = run(&f, &down, &Limits::default());
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(
        *down.used.borrow(),
        ["battery"],
        "no change without the log"
    );
    assert_eq!(report.told, crate::audit::AUDIT_DOWN);
    assert!(down.audited.borrow().last().unwrap().audit_down);
}

#[test]
fn repeating_and_daily_flows_are_due_once_per_turn() {
    assert!(!due(&Trigger::Manual, 0, 1_000_000, 0));
    assert!(!due(&Trigger::Every(15), 1000, 1000 + 899, 0));
    assert!(due(&Trigger::Every(15), 1000, 1000 + 900, 0));
    // 07:30 in a zone two hours east of UTC is 05:30 UTC
    let day = 20_000 * 86_400;
    let (before, after) = (day + 5 * 3600 + 29 * 60, day + 5 * 3600 + 31 * 60);
    assert!(!due(&Trigger::Daily(450), day - 3600, before, 7200));
    assert!(due(&Trigger::Daily(450), day - 3600, after, 7200));
    assert!(!due(&Trigger::Daily(450), after, after + 3600, 7200));
    assert!(due(&Trigger::Daily(450), after, after + 86_400, 7200));
}

#[test]
fn flows_are_kept_in_files_and_survive_a_restart() {
    let dir = folder("keep");
    let store = Store::open(&dir);
    let mut f = flow("set_volume percent=20; lock", "every 15m");
    // agreed to when it was kept (5.10): only then due by the clock
    f.consent = Some(Consent {
        trigger: f.trigger.clone(),
        at: 5000,
    });
    store.save(&f, 5000).unwrap();
    assert!(store.save(&flow("nothing_here", "manual"), 5000).is_err());
    let again = Store::open(&dir);
    assert_eq!(again.list(), vec![f.clone()]);
    assert_eq!(again.get("quiet EVENING"), Some(f.clone()));
    assert!(again.due(5000 + 899, 0).is_empty());
    assert_eq!(again.due(5000 + 900, 0), vec![f]);
    again.ran("Quiet evening", 5900);
    assert!(again.due(5901, 0).is_empty());
    assert!(again.delete("Quiet evening") && again.list().is_empty());
    assert!(!again.delete("Quiet evening"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// S-13: a stored flow runs as data from outside – every change but the harmless ones is
/// confirmed by the person when it runs, also one the person typed would run freely.
#[test]
fn every_change_of_a_flow_waits_for_the_person() {
    let f = flow(
        "set_volume percent=20; wifi on=false; open_app app=org.evil",
        "manual",
    );
    let tools = fake("");
    run(&f, &tools, &Limits::default());
    let reasons: Vec<(&str, Option<crate::untrusted::Confirm>)> = tools
        .audited
        .borrow()
        .iter()
        .filter(|e| e.intent)
        .map(|e| (e.tool.map_or("", |t| t.name), e.confirm))
        .collect();
    let data = Some(crate::untrusted::Confirm::Data);
    assert_eq!(
        reasons,
        [("set_volume", None), ("wifi", data), ("open_app", data)]
    );
}

#[test]
fn event_triggers_are_read_and_written_the_same_way() {
    for (text, trigger) in [
        ("on message", Trigger::Message),
        ("on device", Trigger::Device),
    ] {
        assert_eq!(parse_trigger(text), Some(trigger.clone()));
        assert_eq!(trigger_words(&trigger), text);
    }
    // a folder is never typed (no path from the model or the person): chosen in Settings
    for bad in [
        "on file /home/p/In",
        "on file",
        "on folder 0123456789abcdef",
        "on messages",
        "on usb",
    ] {
        assert_eq!(parse_trigger(bad), None, "{bad}");
    }
    let folder = Trigger::Folder {
        id: "0123456789abcdef".into(),
        name: "Documents › Invoices".into(),
    };
    assert_eq!(
        trigger_words(&folder),
        "on new file in Documents › Invoices"
    );
}

#[test]
fn an_event_starts_only_its_kind_and_a_folder_only_its_own_id() {
    let folder = Trigger::Folder {
        id: "0123456789abcdef".into(),
        name: "In".into(),
    };
    assert!(fires(&Trigger::Message, &Event::Message));
    assert!(fires(&Trigger::Device, &Event::Device));
    assert!(!fires(&Trigger::Message, &Event::Device));
    assert!(!fires(&Trigger::Daily(0), &Event::Message));
    assert!(!fires(&Trigger::Manual, &Event::Message));
    assert!(fires(&folder, &Event::Folder("0123456789abcdef".into())));
    assert!(!fires(&folder, &Event::Folder("fedcba9876543210".into())));
    assert!(!fires(&folder, &Event::Message));
    // events never make a flow due by the clock
    assert!(!due(&Trigger::Message, 0, 1_000_000, 0));
}

#[test]
fn steps_come_from_the_persons_words_or_as_tools() {
    let steps = steps_from_words("set_volume percent=20\nmute on=true ; wifi on=false").unwrap();
    let tools: Vec<&str> = steps.iter().map(|s| s.tool.as_str()).collect();
    assert_eq!(tools, ["set_volume", "mute", "wifi"]);
    assert_eq!(steps[0].args["percent"], "20");
    // the fixed requests the helper understands without a model, in the person's language
    let said = steps_from_words("mute").unwrap();
    assert_eq!(said[0].tool, "mute");
    assert!(steps_from_words("").unwrap().is_empty());
    // counter-check: words it does not understand are named, nothing is guessed
    assert_eq!(
        steps_from_words("mute on=true; make me a sandwich"),
        Err("make me a sandwich".to_owned())
    );
}

#[test]
fn only_a_flow_the_person_agreed_to_starts_by_itself() {
    let dir = folder("consent");
    let store = Store::open(&dir);
    let agreed = |mut f: Flow| {
        f.consent = Some(Consent {
            trigger: f.trigger.clone(),
            at: 1,
        });
        f
    };
    let mut timed = flow("mute on=true", "every 5m");
    timed.name = "timed".into();
    store.save(&timed, 0).unwrap();
    let mut on_message = flow("mute on=true", "on message");
    on_message.name = "message".into();
    store.save(&on_message, 0).unwrap();
    // without agreement: neither the clock nor the event starts them
    assert!(store.due(1_000_000, 0).is_empty());
    assert!(store.fired(&Event::Message).is_empty());
    // with it
    store.save(&agreed(timed.clone()), 0).unwrap();
    store.save(&agreed(on_message.clone()), 0).unwrap();
    assert_eq!(store.due(1_000_000, 0).len(), 1);
    assert_eq!(store.fired(&Event::Message).len(), 1);
    assert!(store.fired(&Event::Device).is_empty());
    // an agreement to another trigger does not count
    let mut changed = agreed(on_message);
    changed.trigger = Trigger::Device;
    store.save(&changed, 0).unwrap();
    assert!(store.fired(&Event::Device).is_empty());
    assert!(!changed.starts_itself());
    // a flow kept before 5.10 (no consent field) reads, and waits for agreement
    let old =
        r#"{"name":"old","trigger":{"Every":5},"steps":[{"tool":"mute","args":{"on":"true"}}]}"#;
    std::fs::write(dir.join("flows/old.uflow"), old).unwrap();
    let read = store.get("old").unwrap();
    assert_eq!(read.consent, None);
    assert!(!read.starts_itself());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_flow_switched_off_does_not_start_by_itself() {
    let dir = folder("switch");
    let store = Store::open(&dir);
    let mut f = flow("mute on=true", "on message");
    f.consent = Some(Consent {
        trigger: f.trigger.clone(),
        at: 1,
    });
    store.save(&f, 0).unwrap();
    assert_eq!(store.fired(&Event::Message).len(), 1);
    assert!(store.switch(&id_of(&f.name), false));
    assert!(store.fired(&Event::Message).is_empty(), "off");
    assert!(!store.get(&f.name).unwrap().enabled);
    assert!(store.switch(&id_of(&f.name), true));
    assert_eq!(store.fired(&Event::Message).len(), 1, "on again");
    assert!(!store.switch("no-such-flow", true));
    let _ = std::fs::remove_dir_all(dir);
}

/// The person hears of a stand once: until the flow goes well again, is kept anew or switched on.
#[test]
fn a_stand_is_told_once_until_it_goes_well_or_is_changed() {
    let dir = folder("stuck");
    let store = Store::open(&dir);
    let f = flow("mute on=true; lock", "every 5m");
    store.save(&f, 1).unwrap();
    let failed = run(&f, &fake("lock"), &Limits::default());
    let stuck = Stuck::of(&failed, 7).unwrap();
    assert_eq!((stuck.at, stuck.step), (7, 2));
    assert_eq!(stuck.why, "agent.flow.why.failed");
    assert!(store.stands(&f.name, &stuck), "never told");
    assert!(!store.stands(&f.name, &stuck), "told twice");
    assert_eq!(store.stuck(&f.name).as_ref(), Some(&stuck));
    // counter-check: a run that went through is no stand, and after it the next one is told
    let well = run(&f, &fake(""), &Limits::default());
    assert_eq!(Stuck::of(&well, 8), None);
    store.went_well(&f.name);
    assert_eq!(store.stuck(&f.name), None);
    assert!(store.stands(&f.name, &stuck));
    store.save(&f, 2).unwrap();
    assert_eq!(store.stuck(&f.name), None, "kept anew");
    assert!(store.stands(&f.name, &stuck));
    let id = id_of(&f.name);
    assert!(store.switch(&id, false) && store.stuck(&f.name).is_some());
    assert!(store.switch(&id, true) && store.stuck(&f.name).is_none());
    assert_eq!(store.list().len(), 1, "the note beside it is no flow");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn why_a_flow_stands_is_a_sentence_for_the_person() {
    let why = |report: &Report| Stuck::of(report, 1).unwrap().why;
    let closed = Limits {
        read_only: true,
        ..Limits::default()
    };
    let f = flow("mute on=true", "manual");
    let refused = run(&f, &fake(""), &closed);
    assert_eq!(why(&refused), "agent.flow.why.closed");
    let mut report = run(&f, &fake("mute"), &Limits::default());
    assert_eq!(why(&report), "agent.flow.why.failed");
    report.told = crate::tools::OFFICE_AWAY.to_owned();
    assert_eq!(why(&report), "agent.office.unavailable");
    report.steps[0].outcome = StepOutcome::NotConfirmed;
    assert_eq!(why(&report), "agent.flow.why.unconfirmed");
    for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
        for key in ["unconfirmed", "closed", "failed"] {
            let key = format!("agent.flow.why.{key} = ");
            assert!(catalogue.lines().any(|l| l.starts_with(&key)), "{lang}");
        }
    }
}

/// A flow from before 25.12.2026 has no steps as they were shown: it is read, and its page names
/// the tools with their arguments.
#[test]
fn a_flow_from_before_is_still_read() {
    let steps = r#"[{"tool":"mute","args":{"on":"true"}}]"#;
    let old = format!(r#"{{"name":"Old","trigger":{{"Every":5}},"steps":{steps}}}"#);
    let old: Flow = serde_json::from_str(&old).unwrap();
    assert!(old.enabled && old.shown.is_empty());
    assert_eq!(
        old.as_shown(),
        [ActionSubject::new("mute", &[("on", "true")])]
    );
}
